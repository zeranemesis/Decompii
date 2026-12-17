package fr.decompii;

import android.app.Activity;
import android.app.ActivityOptions;
import android.content.Intent;
import android.os.Bundle;
import java.io.File;

/**
 * L'icône de l'application, et l'endroit où le moteur revient quand il redémarre. Il laisse alors un mot : un jeu à ouvrir
 * (menu.txt) ou à repréparer (apprendre.txt). Sans mot, la partie est finie : Decompii revient.
 * À part de Ecran : le moteur efface la tâche qu'il rouvre, et Ecran doit y survivre.
 */
public class Lanceur extends Activity {
    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        File files = getExternalFilesDir(null);
        boolean engine = new File(files, "menu.txt").exists() || new File(files, "apprendre.txt").exists();
        Intent next = engine ? new Intent().setClassName(this, Ecran.MOTEUR) : new Intent(this, Ecran.class);
        // Toujours en haut, même si l'icône a été touchée sur l'écran du bas : l'interface y redescend d'elle-même.
        Bundle top = engine ? null : ActivityOptions.makeBasic().setLaunchDisplayId(0).toBundle();
        startActivity(next.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_ANIMATION), top);
        finish();
    }
}
