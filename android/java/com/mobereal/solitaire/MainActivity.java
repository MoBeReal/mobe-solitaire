package com.mobereal.solitaire;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Insets;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.system.ErrnoException;
import android.system.Os;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

import quad_native.QuadNative;

/**
 * The Android side of the game: one full-screen view that the Rust code draws on. It
 * passes on touches, the Back button, and the app coming and going.
 */
public class MainActivity extends Activity {
    static {
        System.loadLibrary("mobe_solitaire");
    }

    /** Tells the game whether it's on screen (src/phone.rs). */
    private static native void setOnScreen(boolean on);

    /** Tells the game that the file it asked for is here, or couldn't be fetched. */
    private static native void fetched(boolean ok);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Where the game keeps its settings, statistics and saved game: the app's own folder.
        try {
            Os.setenv("SOLITAIRE_DIR", getFilesDir().getAbsolutePath(), true);
        } catch (ErrnoException e) {
            Log.w("MoBeSolitaire", "Nothing will be saved", e);
        }
        setVolumeControlStream(AudioManager.STREAM_MUSIC); // the volume keys

        // Use the whole screen, but keep the cards clear of the camera hole.
        // Android before 9 knows no camera holes.
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams window = getWindow().getAttributes();
            window.layoutInDisplayCutoutMode = Build.VERSION.SDK_INT >= 30
                    ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(window);
        }
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        }

        FrameLayout frame = new FrameLayout(this);
        frame.setBackgroundColor(Color.BLACK);
        frame.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets hole = insets.getInsets(WindowInsets.Type.displayCutout());
                view.setPadding(hole.left, hole.top, hole.right, hole.bottom);
                return WindowInsets.CONSUMED;
            }
            DisplayCutout hole = Build.VERSION.SDK_INT >= 28 ? insets.getDisplayCutout() : null;
            if (hole != null) {
                view.setPadding(hole.getSafeInsetLeft(), hole.getSafeInsetTop(),
                        hole.getSafeInsetRight(), hole.getSafeInsetBottom());
            } else {
                view.setPadding(0, 0, 0, 0);
            }
            return insets.consumeSystemWindowInsets();
        });
        GameView game = new GameView(this);
        frame.addView(game);
        setContentView(frame);
        game.requestFocus();
        hideBars();

        QuadNative.activityOnCreate(this);
        showLastCrash();
    }

    /** If the game crashed last time, show the note it left (src/phone.rs), once. */
    private void showLastCrash() {
        File file = new File(getFilesDir(), "crash.txt");
        if (!file.exists()) {
            return;
        }
        String note;
        try {
            note = new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
        } catch (IOException e) {
            note = e.toString();
        }
        file.delete();
        final String text = note;
        new AlertDialog.Builder(this)
                .setTitle("The game stopped unexpectedly last time")
                .setMessage(text)
                .setPositiveButton("Copy", (dialog, which) ->
                        getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("MoBe Solitaire", text)))
                .setNegativeButton("Close", null)
                .show();
    }

    /** Hide the status and navigation bars; swiping from an edge shows them for a moment. */
    private void hideBars() {
        if (Build.VERSION.SDK_INT < 30) {
            // The older way to ask for the same.
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
            return;
        }
        WindowInsetsController bars = getWindow().getInsetsController();
        if (bars != null) {
            bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            bars.hide(WindowInsets.Type.systemBars());
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            hideBars();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        setOnScreen(true); // before the next line, which wakes the game
        QuadNative.activityOnResume();
    }

    @Override
    protected void onPause() {
        setOnScreen(false); // the game saves, then stops drawing
        QuadNative.activityOnPause();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        QuadNative.activityOnDestroy();
        // The Rust side can't start twice in one process. Everything was saved when the
        // app left the screen, so end the process; opening the app again starts a new one.
        Process.killProcess(Process.myPid());
    }

    // miniquad looks these up by name, and the app crashes if one it wants is missing. The
    // game doesn't use them (it never types text, and is always full screen).
    public void setFullScreen(boolean on) {
        runOnUiThread(this::hideBars);
    }

    public void showKeyboard(boolean show) {
    }

    public String getClipboardText() {
        return null;
    }

    public void setClipboardText(String text) {
    }

    /** Called by the game when Back is pressed and there's nothing to close. */
    public void leave() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    /** Called by the game to fetch a file in the background; `fetched` says when it's done. */
    public void fetch(String url, String to) {
        new Thread(() -> {
            boolean ok = false;
            try {
                HttpURLConnection connection = (HttpURLConnection) new URL(url).openConnection();
                connection.setConnectTimeout(15000);
                connection.setReadTimeout(30000);
                connection.setRequestProperty("User-Agent", "MoBeSolitaire");
                try (InputStream in = connection.getInputStream()) { // fails if GitHub refuses
                    Files.copy(in, new File(to).toPath(), StandardCopyOption.REPLACE_EXISTING);
                    ok = true;
                } finally {
                    connection.disconnect();
                }
            } catch (IOException | RuntimeException e) {
                Log.w("MoBeSolitaire", "Couldn't fetch " + url, e);
            }
            fetched(ok);
        }).start();
    }

    /** Called by the game when an update is downloaded: Android's installer takes over. */
    public void installUpdate() {
        open(new Intent(Intent.ACTION_VIEW)
                .setDataAndType(UpdateFile.ADDRESS, UpdateFile.TYPE)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
    }

    /** Called by the game to open a page in the browser. */
    public void openPage(String url) {
        open(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
    }

    private void open(Intent intent) {
        runOnUiThread(() -> {
            try {
                startActivity(intent);
            } catch (RuntimeException e) { // nothing on this phone can open it
                Log.w("MoBeSolitaire", "Couldn't open " + intent, e);
            }
        });
    }

    /** The view the game draws on. */
    private static class GameView extends SurfaceView implements SurfaceHolder.Callback {
        // miniquad's numbers for what a touch is doing.
        private static final int MOVED = 0, ENDED = 1, STARTED = 2;
        private static final int NOBODY = -1;

        /** The finger that's playing. Others are ignored until it lifts. */
        private int finger = NOBODY;

        GameView(Context context) {
            super(context);
            getHolder().addCallback(this);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        public void surfaceCreated(SurfaceHolder holder) {
            QuadNative.surfaceOnSurfaceCreated(holder.getSurface());
        }

        @Override
        public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            if (Build.VERSION.SDK_INT >= 30) {
                // A card game doesn't need 120 frames a second; 60 is easier on the battery.
                holder.getSurface().setFrameRate(60f, Surface.FRAME_RATE_COMPATIBILITY_DEFAULT);
            }
            QuadNative.surfaceOnSurfaceChanged(holder.getSurface(), width, height);
        }

        @Override
        public void surfaceDestroyed(SurfaceHolder holder) {
            QuadNative.surfaceOnSurfaceDestroyed(holder.getSurface());
        }

        @Override
        public boolean onTouchEvent(MotionEvent event) {
            int i = event.getActionIndex();
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    finger = event.getPointerId(i);
                    QuadNative.surfaceOnTouch(0, STARTED, event.getX(i), event.getY(i));
                    break;
                case MotionEvent.ACTION_MOVE:
                    int at = finger == NOBODY ? -1 : event.findPointerIndex(finger);
                    if (at >= 0) {
                        QuadNative.surfaceOnTouch(0, MOVED, event.getX(at), event.getY(at));
                    }
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP:
                    if (event.getPointerId(i) == finger) {
                        finger = NOBODY;
                        QuadNative.surfaceOnTouch(0, ENDED, event.getX(i), event.getY(i));
                    }
                    break;
                case MotionEvent.ACTION_CANCEL:
                    // Android took the touch over (such as for a system swipe). Letting go far
                    // off the table sends any cards back where they came from.
                    if (finger != NOBODY) {
                        finger = NOBODY;
                        QuadNative.surfaceOnTouch(0, MOVED, -10000f, -10000f);
                        QuadNative.surfaceOnTouch(0, ENDED, -10000f, -10000f);
                    }
                    break;
                default:
                    break;
            }
            return true;
        }

        @Override
        public boolean onKeyDown(int keyCode, KeyEvent event) {
            // Volume, media and other system keys go to Android; the game takes Back and the
            // keys of a connected keyboard.
            if (event.isSystem() && keyCode != KeyEvent.KEYCODE_BACK) {
                return super.onKeyDown(keyCode, event);
            }
            if (event.getRepeatCount() == 0) {
                QuadNative.surfaceOnKeyDown(keyCode);
            }
            return true;
        }

        @Override
        public boolean onKeyUp(int keyCode, KeyEvent event) {
            if (event.isSystem() && keyCode != KeyEvent.KEYCODE_BACK) {
                return super.onKeyUp(keyCode, event);
            }
            QuadNative.surfaceOnKeyUp(keyCode);
            return true;
        }
    }
}
