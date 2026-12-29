package fr.decompii;

import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.app.Dialog;
import android.app.NativeActivity;
import android.app.Presentation;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.app.PendingIntent;
import android.app.role.RoleManager;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.hardware.display.DisplayManager;
import android.net.Uri;
import android.opengl.EGL14;
import android.opengl.GLSurfaceView;
import android.hardware.BatteryState;
import android.os.BatteryManager;
import android.os.Build;
import android.os.Bundle;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextUtils;
import android.view.Display;
import android.view.Gravity;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.File;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import javax.microedition.khronos.egl.EGL10;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.egl.EGLContext;
import javax.microedition.khronos.egl.EGLDisplay;
import javax.microedition.khronos.opengles.GL10;

/**
 * La fenêtre de Decompii. Avec un second écran, l'interface passe en bas et cette fenêtre montre en haut la bannière du jeu
 * choisi, comme le menu HOME d'une 3DS. Tout ce que Rust appelle prend et rend des textes : voir `call` dans src/android.rs.
 */
public class Ecran extends NativeActivity {
    static final String MOTEUR = "fr.portnatif.sm3dl.MainActivity";

    static {
        System.loadLibrary("decompii");
    }

    static native boolean touche(int code, boolean down);
    static native void stick(float x, float y);
    static native void axes(float lx, float ly, float rx, float ry, float lt, float rt);
    static native void manette(String name);
    static native void doigt(int action, int id, float x, float y, boolean up);
    static native void texte(String id, String value);
    static native void fichier(String path);
    static native void visible(boolean on);
    static native void theatre();
    /** Faux quand l'image ne changera plus : rien ne sert de la redessiner. */
    static native boolean banniere(int width, int height);

    /** La bannière, en haut ; null sur un appareil à un seul écran. */
    private GLSurfaceView haut;
    /** Ce que montre un écran : la bannière, les menus et le bandeau ; et l'autre : les jeux. */
    private FrameLayout scene, cadre;
    private SurfaceView jeux;
    private volatile boolean inverse;
    private Bas bas;
    /** Par-dessus la bannière : réseau, titre, joueur et heure. */
    private final TextView[] bandeau = new TextView[3];
    /** L'heure et les jauges de batterie, sur une même plaque. */
    private LinearLayout coin;
    private Jauges jauges;

    public String bandeau(String network, String title, String clock, String batteries) {
        runOnUiThread(() -> {
            String[] texts = {network, title, clock};
            for (int i = 0; i < texts.length; i++) {
                bandeau[i].setText(texts[i]);
                bandeau[i].setVisibility(View.VISIBLE);
            }
            largeurs(scene.getWidth());
            coin.setVisibility(View.VISIBLE);
            jauges.montrer(batteries);
        });
        return "";
    }

    /** Une ligne par batterie, « nom|joueur|pour cent|1 si elle charge » : l'appareil (sans nom, joueur 0), puis les manettes qui le disent. */
    public String batteries() {
        // Rien touché encore : le test des boutons montre la première manette branchée.
        if (touchee < 0) for (int id : InputDevice.getDeviceIds()) if (touchee < 0) nommer(InputDevice.getDevice(id));
        StringBuilder out = new StringBuilder();
        Intent state = registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        if (state != null && state.getBooleanExtra(BatteryManager.EXTRA_PRESENT, true)) {
            int level = state.getIntExtra(BatteryManager.EXTRA_LEVEL, -1), scale = state.getIntExtra(BatteryManager.EXTRA_SCALE, 100);
            int status = state.getIntExtra(BatteryManager.EXTRA_STATUS, -1);
            boolean charging = status == BatteryManager.BATTERY_STATUS_CHARGING || status == BatteryManager.BATTERY_STATUS_FULL;
            if (level >= 0 && scale > 0) out.append("|0|").append(level * 100 / scale).append('|').append(charging ? 1 : 0).append('\n');
        }
        if (Build.VERSION.SDK_INT >= 31) {
            int order = 0;
            for (int id : InputDevice.getDeviceIds()) {
                InputDevice device = InputDevice.getDevice(id);
                if (device == null || device.isVirtual() || (device.getSources() & InputDevice.SOURCE_GAMEPAD) != InputDevice.SOURCE_GAMEPAD) continue;
                order++;
                // Le numéro qu'Android donne à la manette (sa diode), sinon l'ordre de branchement.
                int player = device.getControllerNumber() > 0 ? device.getControllerNumber() : order;
                BatteryState battery = device.getBatteryState();
                float level = battery.getCapacity();
                if (!battery.isPresent() || Float.isNaN(level)) continue;
                boolean charging = battery.getStatus() == BatteryState.STATUS_CHARGING || battery.getStatus() == BatteryState.STATUS_FULL;
                out.append(device.getName().replace('\n', ' ')).append('|').append(player).append('|').append(Math.round(level * 100)).append('|').append(charging ? 1 : 0).append('\n');
            }
        }
        return out.toString();
    }

    /** Les jauges, dessinées comme dans l'interface native (battery.rs) : vert, orange sous la moitié, rouge sous un cinquième. */
    /** « J{0} », dans la langue de l'interface : voir `joueur`. */
    private String joueur = "J{0}";

    public String joueur(String format) {
        joueur = format;
        return "";
    }

    private class Jauges extends View {
        private String[][] lignes = new String[0][];
        private final Paint pinceau = new Paint(Paint.ANTI_ALIAS_FLAG);

        Jauges() {
            super(Ecran.this);
        }

        void montrer(String batteries) {
            String[] rows = batteries.isEmpty() ? new String[0] : batteries.split("\n");
            String[][] found = new String[rows.length][];
            for (int i = 0; i < rows.length; i++) {
                int c = rows[i].lastIndexOf('|'), b = rows[i].lastIndexOf('|', c - 1), a = b < 0 ? -1 : rows[i].lastIndexOf('|', b - 1);
                found[i] = a < 0 ? new String[] {"", "0", "0", "0"} : new String[] {rows[i].substring(0, a), rows[i].substring(a + 1, b), rows[i].substring(b + 1, c), rows[i].substring(c + 1)};
            }
            lignes = found;
            setVisibility(found.length == 0 ? GONE : VISIBLE);
            requestLayout();
            invalidate();
        }

        private float large(String[] l) {
            return points(l[1].trim().equals("0") ? 39 : 59);
        }

        @Override
        protected void onMeasure(int w, int h) {
            float width = 0;
            for (String[] l : lignes) width += large(l);
            setMeasuredDimension(Math.round(width), points(16));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float x = 0, mid = getHeight() / 2f, u = points(1);
            int ink = 0xFF2B2B33;
            for (String[] l : lignes) {
                int percent, player;
                try {
                    player = Integer.parseInt(l[1].trim());
                    percent = Math.max(0, Math.min(100, Integer.parseInt(l[2].trim())));
                } catch (NumberFormatException e) {
                    continue;
                }
                boolean charging = l[3].trim().equals("1");
                pinceau.setColor(ink);
                if (player > 0) {
                    // Le joueur de la manette, devant sa jauge : « J1 », traduit côté natif.
                    pinceau.setStyle(Paint.Style.FILL);
                    pinceau.setTextSize(12 * u);
                    pinceau.setTypeface(Typeface.createFromAsset(getAssets(), "rounded_extrabold.ttf"));
                    String label = joueur.replace("{0}", String.valueOf(player));
                    canvas.drawText(label, x, mid + 4 * u, pinceau);
                    x += pinceau.measureText(label) + 4 * u;
                }
                RectF body = new RectF(x, mid - 6.5f * u, x + 23 * u, mid + 6.5f * u);
                pinceau.setStyle(Paint.Style.FILL);
                canvas.drawRoundRect(new RectF(body.right + 0.5f * u, mid - 3 * u, body.right + 3 * u, mid + 3 * u), u, u, pinceau);
                pinceau.setStyle(Paint.Style.STROKE);
                pinceau.setStrokeWidth(1.5f * u);
                canvas.drawRoundRect(new RectF(body.left + 0.75f * u, body.top + 0.75f * u, body.right - 0.75f * u, body.bottom - 0.75f * u), 3 * u, 3 * u, pinceau);
                pinceau.setStyle(Paint.Style.FILL);
                pinceau.setColor(charging || percent > 50 ? 0xFF54CC88 : percent > 20 ? 0xFFF0B44C : 0xFFF27694);
                float inner = body.width() - 6 * u;
                canvas.drawRect(body.left + 3 * u, body.top + 3 * u, body.left + 3 * u + inner * Math.max(percent, 4) / 100f, body.bottom - 3 * u, pinceau);
                if (charging) {
                    float cx = body.centerX();
                    Path bolt = new Path();
                    bolt.moveTo(cx + 1.5f * u, mid - 5 * u);
                    bolt.lineTo(cx - 2 * u, mid + 0.5f * u);
                    bolt.lineTo(cx + 2 * u, mid - 0.5f * u);
                    bolt.lineTo(cx - 1.5f * u, mid + 5 * u);
                    pinceau.setColor(ink);
                    pinceau.setStyle(Paint.Style.STROKE);
                    pinceau.setStrokeWidth(1.6f * u);
                    canvas.drawPath(bolt, pinceau);
                }
                x = body.right + 16 * u;
            }
        }
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        // NativeActivity donnerait les touches directement au code natif, qui ne connaît ni manette ni stick : elles passent par ici.
        getWindow().takeInputQueue(null);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
        if (second() == null) return;
        // L'interface native dessinera dans sa propre vue, qui peut changer d'écran.
        getWindow().takeSurface(null);
        inverse = getPreferences(MODE_PRIVATE).getBoolean("inverse", false);
        scene = new FrameLayout(this);
        jeux = new SurfaceView(this);
        jeux.getHolder().addCallback(this);
        cadre = new FrameLayout(this);
        setContentView(cadre);
    }

    /** L'autre vue : la bannière, par-dessus l'image des fenêtres et des menus, qui vient du contexte graphique de l'interface. */
    public String partager() {
        if (scene == null) return "";
        EGL10 egl = (EGL10) EGLContext.getEGL();
        EGLContext parent = egl.eglGetCurrentContext();
        runOnUiThread(() -> monter(parent));
        return "oui";
    }

    private void monter(EGLContext parent) {
        haut = new GLSurfaceView(this);
        haut.setEGLContextFactory(new GLSurfaceView.EGLContextFactory() {
            @Override
            public EGLContext createContext(EGL10 egl, EGLDisplay display, EGLConfig config) {
                return egl.eglCreateContext(display, config, parent, new int[] {0x3098, 3, EGL10.EGL_NONE}); // EGL_CONTEXT_CLIENT_VERSION
            }

            @Override
            public void destroyContext(EGL10 egl, EGLDisplay display, EGLContext context) {
                egl.eglDestroyContext(display, context);
            }
        });
        haut.setEGLConfigChooser(Ecran::pixels);
        haut.setPreserveEGLContextOnPause(true);
        haut.setRenderer(new GLSurfaceView.Renderer() {
            private int width, height;

            @Override
            public void onSurfaceCreated(GL10 gl, EGLConfig config) {
                theatre();
            }

            @Override
            public void onSurfaceChanged(GL10 gl, int w, int h) {
                width = w;
                height = h;
            }

            @Override
            public void onDrawFrame(GL10 gl) {
                haut.setRenderMode(banniere(width, height) ? GLSurfaceView.RENDERMODE_CONTINUOUSLY : GLSurfaceView.RENDERMODE_WHEN_DIRTY);
            }
        });
        scene.addView(haut);
        // Trois bandeaux côte à côte, sur le grand écran comme sur le petit.
        scene.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> v.post(() -> {
            if (r - l != or - ol) largeurs(r - l); // sinon chaque réglage en relancerait un autre, sans fin
        }));
        for (int i = 0; i < bandeau.length; i++) {
            bandeau[i] = mots("", 15, 0xFF2B2B33, true);
            bandeau[i].setBackground(plaque(0xC8FFFFFF, 0x20000000, points(18)));
            bandeau[i].setPadding(points(16), points(6), points(16), points(6));
            bandeau[i].setSingleLine();
            bandeau[i].setEllipsize(TextUtils.TruncateAt.END);
            bandeau[i].setVisibility(View.INVISIBLE);
            FrameLayout.LayoutParams place = new FrameLayout.LayoutParams(FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | new int[] {Gravity.START, Gravity.CENTER_HORIZONTAL, Gravity.END}[i]);
            place.setMargins(points(12), points(10), points(12), 0);
            if (i < 2) {
                scene.addView(bandeau[i], place);
                continue;
            }
            // L'heure partage sa plaque avec les jauges, rangées devant elle.
            coin = new LinearLayout(this);
            coin.setGravity(Gravity.CENTER_VERTICAL);
            coin.setBackground(bandeau[i].getBackground());
            coin.setPadding(points(14), 0, 0, 0);
            coin.setVisibility(View.INVISIBLE);
            bandeau[i].setBackground(null);
            jauges = new Jauges();
            jauges.setVisibility(View.GONE);
            coin.addView(jauges);
            coin.addView(bandeau[i]);
            scene.addView(coin, place);
        }
        largeurs(scene.getWidth()); // la vue a souvent déjà sa taille : l'écouteur ne serait pas appelé
    }

    private void largeurs(int width) {
        if (width == 0) return;
        for (TextView text : bandeau) {
            text.setMaxWidth(width * (text == bandeau[2] ? 32 : text == bandeau[1] ? 34 : 30) / 100);
            // L'heure doit tenir en entier, et un long titre aussi.
            text.setTextSize((width < 1500 ? 11 : 15) * (text == bandeau[1] && text.length() > 26 ? 0.8f : 1f));
        }
    }

    /** Chaque vue sur son écran, selon le choix du joueur. */
    private void ranger() {
        if (bas == null) return;
        for (View view : new View[] {jeux, scene})
            if (view.getParent() != null) ((ViewGroup) view.getParent()).removeView(view);
        cadre.addView(inverse ? jeux : scene);
        bas.cadre.addView(inverse ? scene : jeux);
    }

    /** Les jeux sur l'écran du haut (« oui ») ou du bas. */
    public String ecrans(String up) {
        getPreferences(MODE_PRIVATE).edit().putBoolean("inverse", up.equals("oui")).apply();
        runOnUiThread(() -> {
            inverse = up.equals("oui");
            ranger();
        });
        return "";
    }

    public String inverse() {
        return inverse ? "oui" : "";
    }

    /** La fenêtre de l'écran où l'on choisit ses jeux, ou l'autre. */
    private Window fenetre(boolean games) {
        return bas == null || games == inverse ? getWindow() : bas.getWindow();
    }

    /** Des bords lissés si la puce sait le faire : ces modèles ont peu de triangles et de grands contours. */
    private static EGLConfig pixels(EGL10 egl, EGLDisplay display) {
        for (int samples : new int[] {4, 0}) {
            EGLConfig[] found = new EGLConfig[1];
            int[] count = new int[1];
            int[] wanted = {EGL10.EGL_RED_SIZE, 8, EGL10.EGL_GREEN_SIZE, 8, EGL10.EGL_BLUE_SIZE, 8, EGL10.EGL_DEPTH_SIZE, 24,
                EGL10.EGL_RENDERABLE_TYPE, 0x40, EGL10.EGL_SAMPLES, samples, EGL10.EGL_NONE}; // 0x40 : OpenGL ES 3
            if (egl.eglChooseConfig(display, wanted, found, 1, count) && count[0] > 0) return found[0];
        }
        throw new IllegalStateException("aucun format d'image");
    }

    private Display second() {
        for (Display d : getSystemService(DisplayManager.class).getDisplays(DisplayManager.DISPLAY_CATEGORY_PRESENTATION))
            if (d.getDisplayId() != getWindowManager().getDefaultDisplay().getDisplayId()) return d;
        return null;
    }

    /** L'écran du bas : l'interface, et les doigts. */
    private class Bas extends Presentation {
        final FrameLayout cadre = new FrameLayout(Ecran.this);

        Bas(Display display) {
            super(Ecran.this, display, android.R.style.Theme_DeviceDefault_NoActionBar_Fullscreen);
        }

        @Override
        protected void onCreate(Bundle saved) {
            super.onCreate(saved);
            setCancelable(false);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
            setContentView(cadre);
        }

        @Override
        public void onWindowFocusChanged(boolean focus) {
            if (focus) plein(getWindow().getDecorView());
            Ecran.super.onWindowFocusChanged(focus || Ecran.this.hasWindowFocus());
        }

        // Toucher cet écran lui donne aussi la manette.
        @Override
        public boolean dispatchKeyEvent(KeyEvent e) {
            return Ecran.this.dispatchKeyEvent(e);
        }

        @Override
        public boolean dispatchGenericMotionEvent(MotionEvent e) {
            return Ecran.this.dispatchGenericMotionEvent(e);
        }

        @Override
        public boolean dispatchTouchEvent(MotionEvent e) {
            return doigts(e, inverse);
        }
    }

    @Override
    protected void onStart() {
        super.onStart();
        visible(true);
        Display display = scene == null ? null : second();
        if (display == null) return;
        bas = new Bas(display);
        bas.show();
        ranger();
    }

    @Override
    protected void onResume() {
        super.onResume();
        menu = accueil().equals(getPackageName());
        if (haut != null) haut.onResume();
    }

    @Override
    protected void onPause() {
        if (haut != null) haut.onPause();
        super.onPause();
    }

    @Override
    protected void onStop() {
        visible(false);
        // Le jeu a besoin des deux écrans.
        if (bas != null) bas.dismiss();
        bas = null;
        super.onStop();
    }

    private static void plein(View decor) {
        decor.setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        // Le code natif ne connaît qu'une fenêtre : elle est active dès que l'un des deux écrans l'est.
        super.onWindowFocusChanged(focus || bas != null && bas.getWindow().getDecorView().hasWindowFocus());
        if (focus) plein(getWindow().getDecorView());
    }

    @Override
    protected void onDestroy() {
        // La boucle de winit ne se rouvre pas dans un même processus : la prochaine ouverture en aura un neuf.
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        boolean down = e.getAction() == KeyEvent.ACTION_DOWN;
        if (down && e.getRepeatCount() > 0) return true;
        nommer(e.getDevice());
        return touche(e.getKeyCode(), down) || super.dispatchKeyEvent(e);
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent e) {
        if (!e.isFromSource(InputDevice.SOURCE_JOYSTICK)) return super.dispatchGenericMotionEvent(e);
        float x = e.getAxisValue(MotionEvent.AXIS_HAT_X), y = e.getAxisValue(MotionEvent.AXIS_HAT_Y);
        boolean hat = x != 0 || y != 0;
        stick(hat ? x : e.getAxisValue(MotionEvent.AXIS_X), hat ? y : e.getAxisValue(MotionEvent.AXIS_Y));
        nommer(e.getDevice());
        axes(e.getAxisValue(MotionEvent.AXIS_X), e.getAxisValue(MotionEvent.AXIS_Y), e.getAxisValue(MotionEvent.AXIS_Z), e.getAxisValue(MotionEvent.AXIS_RZ),
            Math.max(e.getAxisValue(MotionEvent.AXIS_LTRIGGER), e.getAxisValue(MotionEvent.AXIS_BRAKE)), Math.max(e.getAxisValue(MotionEvent.AXIS_RTRIGGER), e.getAxisValue(MotionEvent.AXIS_GAS)));
        return true;
    }

    /** La dernière manette touchée, dite une fois : c'est elle que le test des boutons montre. */
    private int touchee = -1;

    private void nommer(InputDevice device) {
        if (device == null || device.getId() == touchee || (device.getSources() & InputDevice.SOURCE_GAMEPAD) != InputDevice.SOURCE_GAMEPAD) return;
        touchee = device.getId();
        manette(device.getName());
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        return doigts(e, scene != null && !inverse);
    }

    /** `up` : sur l'écran de la bannière et des menus. */
    private static boolean doigts(MotionEvent e, boolean up) {
        int action = e.getActionMasked();
        if (action == MotionEvent.ACTION_MOVE || action == MotionEvent.ACTION_CANCEL) {
            for (int i = 0; i < e.getPointerCount(); i++) doigt(action, e.getPointerId(i), e.getX(i), e.getY(i), up);
        } else {
            boolean down = action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN;
            int i = e.getActionIndex();
            doigt(down ? MotionEvent.ACTION_DOWN : MotionEvent.ACTION_UP, e.getPointerId(i), e.getX(i), e.getY(i), up);
        }
        return true;
    }

    // ---- le moteur, dans son propre processus ----

    private ActivityManager.AppTask partie() {
        for (ActivityManager.AppTask task : getSystemService(ActivityManager.class).getAppTasks()) {
            ActivityManager.RecentTaskInfo info = task.getTaskInfo();
            if (info.numActivities > 0 && info.baseActivity != null && info.baseActivity.getClassName().equals(MOTEUR)) return task;
        }
        return null;
    }

    private int processus() {
        for (ActivityManager.RunningAppProcessInfo p : getSystemService(ActivityManager.class).getRunningAppProcesses())
            if (p.processName.equals(getPackageName())) return p.pid;
        return 0;
    }

    public String ouvrir() {
        forcer(); // un ancien processus vide garderait les variables de la partie d'avant
        startActivity(new Intent().setClassName(this, MOTEUR).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        return "";
    }

    public String vivant() {
        return partie() != null && processus() != 0 ? "oui" : "";
    }

    public String reprendre() {
        ActivityManager.AppTask task = partie();
        if (task != null) task.moveToFront();
        return "";
    }

    public String arreter() {
        ActivityManager.AppTask task = partie();
        if (task != null) task.finishAndRemoveTask();
        return "";
    }

    public String forcer() {
        arreter();
        int pid = processus();
        if (pid != 0) android.os.Process.killProcess(pid);
        return "";
    }

    /** Pourquoi le moteur s'est arrêté après cet instant, en millisecondes ; vide : normalement. */
    public String fin(String since) {
        if (Build.VERSION.SDK_INT < 30) return "";
        for (ApplicationExitInfo e : getSystemService(ActivityManager.class).getHistoricalProcessExitReasons(null, 0, 8)) {
            if (!e.getProcessName().equals(getPackageName())) continue;
            if (e.getTimestamp() < Long.parseLong(since)) return "";
            switch (e.getReason()) {
                case ApplicationExitInfo.REASON_CRASH:
                case ApplicationExitInfo.REASON_CRASH_NATIVE: return "plantage";
                case ApplicationExitInfo.REASON_ANR: return "fige";
                case ApplicationExitInfo.REASON_LOW_MEMORY: return "memoire";
                case ApplicationExitInfo.REASON_EXIT_SELF: return e.getStatus() == 0 ? "" : "journal";
                default: return "";
            }
        }
        return "";
    }

    public String bibliotheques() {
        return getApplicationInfo().nativeLibraryDir;
    }

    public String langue() {
        return getResources().getConfiguration().getLocales().get(0).toLanguageTag();
    }

    public String version() throws Exception {
        return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
    }

    // ---- ce qu'Android fait mieux que nous ----

    public String deux() {
        return haut == null ? "" : "oui";
    }

    /** Une nouvelle bannière attend. */
    public String lever() {
        if (haut != null) haut.requestRender();
        return "";
    }

    private static final Intent ACCUEIL = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME);
    /** Relu à chaque retour : les réglages d'Android peuvent l'avoir changé. */
    private volatile boolean menu;

    private String accueil() {
        ResolveInfo now = getPackageManager().resolveActivity(ACCUEIL, PackageManager.MATCH_DEFAULT_ONLY);
        return now == null ? "" : now.activityInfo.packageName;
    }

    /** Decompii est-il le menu de la console ? */
    public String menu() {
        return menu ? "oui" : "";
    }

    /** Android montre sa propre demande, ou sa page de réglage : lui seul peut changer de menu. */
    public String devenirMenu(String ask) {
        if (!menu) getPreferences(MODE_PRIVATE).edit().putString("ancien menu", accueil()).apply();
        runOnUiThread(() -> {
            if (!ask.isEmpty() && Build.VERSION.SDK_INT >= 29) {
                startActivityForResult(getSystemService(RoleManager.class).createRequestRoleIntent(RoleManager.ROLE_HOME), 3);
            } else {
                startActivity(new Intent(android.provider.Settings.ACTION_HOME_SETTINGS));
            }
        });
        return "";
    }

    /** Le menu d'Android, avec les autres applications : celui d'avant, sinon le premier trouvé. */
    public String autres() {
        String before = getPreferences(MODE_PRIVATE).getString("ancien menu", "");
        ActivityInfo found = null;
        for (ResolveInfo one : getPackageManager().queryIntentActivities(ACCUEIL, PackageManager.MATCH_DEFAULT_ONLY)) {
            // Priorité négative : l'écran d'attente d'Android, pas un menu.
            if (one.priority < 0 || one.activityInfo.packageName.equals(getPackageName())) continue;
            if (found == null || one.activityInfo.packageName.equals(before)) found = one.activityInfo;
        }
        if (found == null) return "";
        startActivity(new Intent(ACCUEIL).setClassName(found.packageName, found.name).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        return "oui";
    }

    /** « wifi|bluetooth|son|luminosité », en pour cent ; vide quand Android ne le dit pas. */
    public String appareil() {
        android.media.AudioManager audio = getSystemService(android.media.AudioManager.class);
        int music = android.media.AudioManager.STREAM_MUSIC, most = Math.max(1, audio.getStreamMaxVolume(music));
        int light = android.provider.Settings.System.getInt(getContentResolver(), android.provider.Settings.System.SCREEN_BRIGHTNESS, -1);
        return etat(android.provider.Settings.Global.WIFI_ON) + "|" + etat(android.provider.Settings.Global.BLUETOOTH_ON) + "|"
            + Math.round(audio.getStreamVolume(music) * 100f / most) + "|" + (light < 0 ? "" : String.valueOf(Math.min(100, Math.round(light * 100f / 255))));
    }

    private String etat(String key) {
        int value = android.provider.Settings.Global.getInt(getContentResolver(), key, -1);
        return value < 0 ? "" : value == 0 ? "0" : "1";
    }

    public String son(String up) {
        getSystemService(android.media.AudioManager.class).adjustStreamVolume(android.media.AudioManager.STREAM_MUSIC,
            up.isEmpty() ? android.media.AudioManager.ADJUST_LOWER : android.media.AudioManager.ADJUST_RAISE, 0);
        return "";
    }

    public String lumiere(String up) {
        if (!android.provider.Settings.System.canWrite(this)) {
            startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_WRITE_SETTINGS, Uri.parse("package:" + getPackageName())));
            return "";
        }
        int now = android.provider.Settings.System.getInt(getContentResolver(), android.provider.Settings.System.SCREEN_BRIGHTNESS, 128);
        android.provider.Settings.System.putInt(getContentResolver(), android.provider.Settings.System.SCREEN_BRIGHTNESS, Math.max(10, Math.min(255, now + (up.isEmpty() ? -13 : 13))));
        return "";
    }

    /** Le panneau du Wi-Fi s'ouvre par-dessus Decompii ; le Bluetooth et le reste ont leur page. */
    public String reglage(String page) {
        String action = page.equals("wifi") ? (Build.VERSION.SDK_INT >= 29 ? android.provider.Settings.Panel.ACTION_WIFI : android.provider.Settings.ACTION_WIFI_SETTINGS)
            : page.equals("bluetooth") ? android.provider.Settings.ACTION_BLUETOOTH_SETTINGS : android.provider.Settings.ACTION_SETTINGS;
        startActivity(new Intent(action));
        return "";
    }

    public String quitter() {
        runOnUiThread(this::finishAndRemoveTask);
        return "";
    }

    public String copier(String text) {
        runOnUiThread(() -> getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Decompii", text)));
        return "";
    }

    /** Les couleurs du thème : plaque, bord, champ, texte, texte discret, accent, encre sur l'accent. */
    private final int[] teintes = new int[7];

    public String teintes(String colors) {
        String[] parts = colors.split(" ");
        for (int i = 0; i < teintes.length; i++) teintes[i] = Color.parseColor(parts[i]);
        return "";
    }

    private int points(float dp) {
        return Math.round(dp * getResources().getDisplayMetrics().density);
    }

    private static GradientDrawable plaque(int fill, int edge, int radius) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(fill);
        shape.setCornerRadius(radius);
        shape.setStroke(2, edge);
        return shape;
    }

    private TextView mots(String text, float size, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setTypeface(Typeface.createFromAsset(getAssets(), bold ? "rounded_extrabold.ttf" : "rounded_medium.ttf"));
        return view;
    }

    private void bouton(LinearLayout row, String label, boolean main, Runnable action) {
        TextView view = mots(label, 15, teintes[main ? 6 : 3], true);
        view.setGravity(Gravity.CENTER);
        view.setBackground(plaque(teintes[main ? 5 : 2], teintes[main ? 5 : 1], points(22)));
        view.setPadding(points(24), 0, points(24), 0);
        view.setFocusable(true);
        view.setOnFocusChangeListener((v, focus) -> v.setScaleX(focus ? 1.08f : 1));
        view.setOnClickListener(v -> action.run());
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, points(44));
        place.leftMargin = points(10);
        row.addView(view, place);
    }

    /** Une carte aux couleurs de Decompii, au-dessus de cette fenêtre. */
    private Dialog carte(Window home, String title, View content, int height, String ok, Runnable action) {
        Dialog box = new Dialog(home.getContext(), android.R.style.Theme_DeviceDefault_Dialog_NoActionBar);
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(plaque(teintes[0], teintes[1], points(26)));
        card.setPadding(points(22), points(18), points(22), points(18));
        card.addView(mots(title, 19, teintes[3], true));
        LinearLayout.LayoutParams middle = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, height);
        middle.topMargin = middle.bottomMargin = points(14);
        card.addView(content, middle);
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.END);
        if (action != null) bouton(row, "Annuler", false, box::dismiss);
        bouton(row, ok, true, () -> {
            if (action != null) action.run();
            box.dismiss();
        });
        card.addView(row);
        box.setContentView(card);
        Window window = box.getWindow();
        // Type d'une Presentation : une boîte ordinaire n'a pas le droit de s'ouvrir sur l'écran du bas.
        if (home != getWindow()) window.setType(home.getAttributes().type);
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        int width = home.getDecorView().getWidth();
        window.setLayout(Math.min(width * 9 / 10, points(620)), LinearLayout.LayoutParams.WRAP_CONTENT);
        return box;
    }

    public String ecrire(String id, String hint, String value, String limit, String secret) {
        runOnUiThread(() -> {
            Window home = fenetre(true); // sous les doigts, avec le clavier
            EditText edit = new EditText(home.getContext());
            edit.setSingleLine();
            if (!secret.isEmpty()) edit.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
            edit.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
            edit.setFilters(new InputFilter[] {new InputFilter.LengthFilter(Integer.parseInt(limit))});
            edit.setText(value);
            edit.setSelection(edit.length());
            edit.setTextSize(17);
            edit.setTextColor(teintes[3]);
            edit.setHighlightColor(teintes[5] & 0x00FFFFFF | 0x60000000);
            edit.setTypeface(Typeface.createFromAsset(getAssets(), "rounded_medium.ttf"));
            edit.setBackground(plaque(teintes[2], teintes[5], points(16)));
            edit.setPadding(points(18), 0, points(18), 0);
            if (Build.VERSION.SDK_INT >= 29) {
                GradientDrawable cursor = plaque(teintes[5], teintes[5], 0);
                cursor.setSize(points(2), 0);
                edit.setTextCursorDrawable(cursor);
            }
            Runnable done = () -> texte(id, edit.getText().toString());
            Dialog box = carte(home, hint, edit, points(52), "Valider", done);
            edit.setOnEditorActionListener((v, action, e) -> {
                done.run();
                box.dismiss();
                return true;
            });
            // En haut de l'écran, pour que le clavier ne recouvre rien.
            WindowManager.LayoutParams place = box.getWindow().getAttributes();
            place.gravity = Gravity.TOP;
            place.y = points(8);
            box.getWindow().setAttributes(place);
            box.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING);
            box.show();
            edit.requestFocus();
            edit.postDelayed(() -> edit.getContext().getSystemService(InputMethodManager.class).showSoftInput(edit, 0), 150);
        });
        return "";
    }

    public String montrer(String title, String text) {
        runOnUiThread(() -> {
            TextView words = mots(text, 11, teintes[3], false);
            words.setTypeface(Typeface.MONOSPACE);
            ScrollView scroll = new ScrollView(this);
            scroll.addView(words);
            Window home = fenetre(false);
            int tall = home.getDecorView().getHeight();
            carte(home, title, scroll, tall * 6 / 10, "Fermer", null).show();
            scroll.post(() -> scroll.fullScroll(View.FOCUS_DOWN));
        });
        return "";
    }

    /** Installe l'APK téléchargé par-dessus celui-ci ; Android demande l'accord de l'utilisateur. */
    public String installer(String chemin) {
        try {
            if (Build.VERSION.SDK_INT >= 26 && !getPackageManager().canRequestPackageInstalls()) {
                startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName())));
                return "autoriser";
            }
            java.io.File apk = new java.io.File(chemin);
            PackageInstaller pi = getPackageManager().getPackageInstaller();
            PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            // Android 12 et plus : une appli qui s'est installée elle-même se met à jour sans demander ; la première fois, il demande.
            if (Build.VERSION.SDK_INT >= 31) params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
            int id = pi.createSession(params);
            try (PackageInstaller.Session s = pi.openSession(id)) {
                try (java.io.InputStream in = new java.io.FileInputStream(apk); java.io.OutputStream out = s.openWrite("decompii", 0, apk.length())) {
                    byte[] b = new byte[1 << 16];
                    for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
                    s.fsync(out);
                }
                // Android rend la réponse ici (onNewIntent) : la fenêtre d'accord à montrer, ou l'échec.
                Intent retour = new Intent(this, Ecran.class).setAction(INSTALLE);
                int mutable = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
                s.commit(PendingIntent.getActivity(this, id, retour, PendingIntent.FLAG_UPDATE_CURRENT | mutable).getIntentSender());
            }
            return "";
        } catch (Exception e) {
            return e.toString();
        }
    }

    private static final String INSTALLE = "fr.decompii.INSTALLE";

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (!INSTALLE.equals(intent.getAction())) return;
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent accord = intent.getParcelableExtra(Intent.EXTRA_INTENT);
            if (accord != null) startActivity(accord.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            String why = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            android.widget.Toast.makeText(this, why != null ? why : "Installation : " + status, android.widget.Toast.LENGTH_LONG).show();
        }
    }

    public String choisir(String type) {
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type), 1);
        return "";
    }

    /** La copie des sauvegardes, faite : le joueur choisit où la ranger (Téléchargements, carte SD…). */
    private String aExporter;

    public String exporter(String chemin) {
        aExporter = chemin;
        runOnUiThread(() -> startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType("application/zip").putExtra(Intent.EXTRA_TITLE, chemin.endsWith("accueil-decompii.zip") ? "accueil-decompii.zip" : "sauvegardes-decompii.zip"), 2));
        return "";
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        Uri from = data == null ? null : data.getData();
        if (from == null) return;
        if (request == 2) {
            String chemin = aExporter;
            new Thread(() -> {
                try (java.io.OutputStream out = getContentResolver().openOutputStream(from)) {
                    Files.copy(new File(chemin).toPath(), out);
                    runOnUiThread(() -> android.widget.Toast.makeText(this, "✔", android.widget.Toast.LENGTH_SHORT).show());
                } catch (Exception e) {
                    android.util.Log.e("decompii", "copie des sauvegardes", e);
                    runOnUiThread(() -> android.widget.Toast.makeText(this, e.getMessage(), android.widget.Toast.LENGTH_LONG).show());
                }
            }).start();
            return;
        }
        new Thread(() -> {
            File copy = new File(getCacheDir(), "choisi");
            try (InputStream in = getContentResolver().openInputStream(from)) {
                Files.copy(in, copy.toPath(), StandardCopyOption.REPLACE_EXISTING);
                fichier(copy.getPath());
            } catch (Exception e) {
                android.util.Log.e("decompii", "fichier choisi illisible", e);
            }
        }).start();
    }
}
