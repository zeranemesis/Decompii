r"""Met Decompii dans l'APK de ctrnative : `python android/apk.py moteur.apk AndroidManifest.xml sortie.apk`.

Le manifeste est celui du moteur, en texte. L'APK rendu garde son identité (paquet) : signé par la même clé, il s'installe
par-dessus et retrouve jeux et sauvegardes. Clé : celle de debug, sinon le dossier DECOMPII_CLES (nouvelle clé, ancienne,
et la lignée qui prouve à Android que l'une remplace l'autre).
Il faut le SDK (ANDROID_HOME), son NDK, un JDK et `rustup target add aarch64-linux-android`."""
import os, re, subprocess, sys, tempfile, zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SDK = Path(os.environ.get("ANDROID_HOME") or Path.home() / "AppData/Local/Android/Sdk")
newest = lambda d: max((SDK / d).iterdir(), key=lambda p: [int(n) for n in re.findall(r"\d+", p.name)])
TOOLS, JAR = newest("build-tools"), newest("platforms") / "android.jar"
BIN = next((newest("ndk") / "toolchains/llvm/prebuilt").iterdir()) / "bin"
EXE, CMD, BAT = (".exe", ".cmd", ".bat") if os.name == "nt" else ("", "", "")
# Android ne laisse lancer un programme que depuis le dossier des bibliothèques, sous leur forme de nom.
LIB, TOOL = "lib/arm64-v8a/libdecompii.so", "lib/arm64-v8a/libarchiver.so"

# L'icône ouvre Decompii, dans son propre processus ; le moteur reste tel quel, sans icône à lui.
ACTIVITIES = """
        <activity android:name="fr.decompii.Lanceur" android:process=":decompii" android:exported="true"
            android:theme="@android:style/Theme.NoDisplay" android:taskAffinity="fr.decompii.lanceur" android:excludeFromRecents="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.HOME" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>
        </activity>
        <activity android:name="fr.decompii.Ecran" android:process=":decompii" android:exported="false"
            android:theme="@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen" android:taskAffinity="fr.decompii"
            android:launchMode="singleTask" android:screenOrientation="sensorLandscape" android:windowSoftInputMode="adjustNothing"
            android:configChanges="density|fontScale|keyboard|keyboardHidden|layoutDirection|locale|navigation|orientation|screenLayout|screenSize|smallestScreenSize|uiMode">
            <meta-data android:name="android.app.lib_name" android:value="decompii" />
        </activity>
    </application>"""


QUERIES = """<queries>
        <intent>
            <action android:name="android.intent.action.MAIN" />
            <category android:name="android.intent.category.HOME" />
        </intent>
    </queries>
    """


def run(*cmd, **more):
    subprocess.run([str(c) for c in cmd], check=True, **more)


def manifest(text):
    text, engines = re.subn(r"<intent-filter>.*?</intent-filter>", "", text, flags=re.S)
    assert engines == 1, "le manifeste du moteur n'a pas la forme attendue"
    for wanted in ("INTERNET", "ACCESS_NETWORK_STATE", "WRITE_SETTINGS"):
        if f"permission.{wanted}\"" not in text:
            text = text.replace("<application", f'<uses-permission android:name="android.permission.{wanted}" />\n    <application', 1)
    # Pour retrouver le menu d'Android quand Decompii prend sa place.
    text = text.replace("<application", QUERIES + "<application", 1)
    text = re.sub(r'(<application[^>]*?android:label=)"[^"]*"', r'\1"Decompii" android:icon="@mipmap/icone"', text, count=1)
    return text.replace("</application>", ACTIVITIES.lstrip("\n"), 1)


def main(engine, engine_manifest, out):
    env, clang = dict(os.environ), BIN / f"aarch64-linux-android28-clang{CMD}"
    env.update(CC_aarch64_linux_android=str(clang), CXX_aarch64_linux_android=str(BIN / f"aarch64-linux-android28-clang++{CMD}"),
               AR_aarch64_linux_android=str(BIN / f"llvm-ar{EXE}"), CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=str(clang))
    run("cargo", "build", "--release", "--target", "aarch64-linux-android", "--features", "android", "--example", "decompii-android", cwd=ROOT, env=env)
    target = Path(env.get("CARGO_TARGET_DIR", ROOT / "target"))
    library = target / "aarch64-linux-android/release/examples/libdecompii_android.so"
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        run(clang, "-O2", "-s", "-o", tmp / "archiver", HERE / "archiver.c", "-ldl")
        run("javac", "-nowarn", "--release", "11", "-cp", JAR, "-d", tmp / "classes", *(HERE / "fr/decompii").glob("*.java"))
        run(TOOLS / f"d8{BAT}", "--release", "--min-api", "28", "--lib", JAR, "--output", tmp, *(tmp / "classes").rglob("*.class"))
        (tmp / "AndroidManifest.xml").write_text(manifest(Path(engine_manifest).read_text(encoding="utf-8")), encoding="utf-8")
        run(TOOLS / f"aapt2{EXE}", "compile", "--dir", HERE / "res", "-o", tmp / "res.zip")
        run(TOOLS / f"aapt2{EXE}", "link", "-I", JAR, "--manifest", tmp / "AndroidManifest.xml", "-A", ROOT / "assets/fonts", "-o", tmp / "base.apk", tmp / "res.zip")
        with zipfile.ZipFile(engine) as old, zipfile.ZipFile(tmp / "base.apk") as base, zipfile.ZipFile(tmp / "plein.apk", "w") as new:
            # Un APK qui contient déjà Decompii : son code est remplacé, pas ajouté une deuxième fois.
            ours = {n for n in old.namelist() if n.endswith(".dex") and b"Lfr/decompii/Ecran;" in old.read(n)}
            kept = [i for i in old.infolist() if i.filename not in ours | {LIB, TOOL} | set(base.namelist()) and not i.filename.startswith(("META-INF/", "res/"))]
            for item in kept:
                new.writestr(item, old.read(item))
            for item in base.infolist():
                new.writestr(item, base.read(item))
            dexes = sum(i.filename.endswith(".dex") for i in kept)
            new.write(tmp / "classes.dex", f"classes{dexes + 1}.dex", compress_type=zipfile.ZIP_DEFLATED)
            new.write(library, LIB, compress_type=zipfile.ZIP_DEFLATED)
            new.write(tmp / "archiver", TOOL, compress_type=zipfile.ZIP_DEFLATED)
        run(TOOLS / f"zipalign{EXE}", "-f", "-p", "4", tmp / "plein.apk", tmp / "aligne.apk")
        keys, secret = os.environ.get("DECOMPII_CLES"), "android"
        signers = ["--ks", Path.home() / ".android/debug.keystore", "--ks-pass", "pass:android"]
        if keys:
            keys, secret = Path(keys), (Path(keys) / "android.motdepasse").read_text().strip()
            # 28 : dès le plus vieil Android accepté, sans quoi l'ancienne clé, que tout le monde peut ouvrir, y vaudrait encore.
            signers = ["--ks", keys / "ancienne-cle-android.keystore", "--ks-pass", "pass:android", "--next-signer", "--ks", keys / "android.jks",
                       "--ks-pass", "env:DECOMPII_CLE", "--lineage", keys / "android.lignee", "--rotation-min-sdk-version", "28"]
        run(TOOLS / f"apksigner{BAT}", "sign", *signers, "--out", out, tmp / "aligne.apk", env=dict(os.environ, DECOMPII_CLE=secret))
    print(out, Path(out).stat().st_size >> 20, "Mo")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
