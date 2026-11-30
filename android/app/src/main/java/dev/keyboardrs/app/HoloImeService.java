package dev.keyboardrs.app;

import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.SurfaceTexture;
import android.inputmethodservice.InputMethodService;
import android.media.AudioManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.FrameLayout;

import java.nio.ByteBuffer;
import java.text.BreakIterator;

/** Thin Android InputMethodService hosting a direct OpenGL ES 3.0 TextureView driven by Rust.
 *  100% local-only — zero network permissions. */
public class HoloImeService extends InputMethodService {
    static { System.loadLibrary("keyboard"); }

    private static final int INPUT_FLAG_NO_LEARNING    = 1 << 0;
    private static final int INPUT_FLAG_NO_SUGGESTIONS = 1 << 1;
    private static final int INPUT_FLAG_NO_AUTO_CAP    = 1 << 2;
    private static final int INPUT_FLAG_NUMERIC        = 1 << 3;
    private static final String EXTRA_IS_SENSITIVE     = "android.content.extra.IS_SENSITIVE";

    private final Handler main = new Handler(Looper.getMainLooper());
    private TextureView textureView;
    private Surface glSurface = null;
    private SurfaceTexture boundTexture = null;
    private ClipboardManager clipboard;
    private Vibrator vibrator;
    private AudioManager audioManager;
    private int bottomInsetPx = 0;
    private boolean initialized = false;

    private final ClipboardManager.OnPrimaryClipChangedListener clipListener = this::capturePrimaryClip;

    @Override
    public void onCreate() {
        super.onCreate();
        float density = getResources().getDisplayMetrics().density;
        vibrator = (Vibrator) getSystemService(VIBRATOR_SERVICE);
        audioManager = (AudioManager) getSystemService(AUDIO_SERVICE);
        nativeInit(this, getFilesDir().getAbsolutePath(), density);
        initialized = true;

        clipboard = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
        if (clipboard != null) {
            try {
                clipboard.addPrimaryClipChangedListener(clipListener);
                capturePrimaryClip();
            } catch (RuntimeException ignored) {}
        }
    }

    @Override
    public void onDestroy() {
        if (clipboard != null) {
            try { clipboard.removePrimaryClipChangedListener(clipListener); } catch (RuntimeException ignored) {}
        }
        detachSurface();
        super.onDestroy();
    }

    private void attachSurfaceTexture(SurfaceTexture st) {
        if (st == null) return;
        if (glSurface != null) {
            nativeSurfaceDestroyed();
            try { glSurface.release(); } catch (Throwable ignored) {}
            glSurface = null;
        }
        boundTexture = st;
        glSurface = new Surface(st);
        nativeSurfaceReady(glSurface, bottomInsetPx);
    }

    private void detachSurface() {
        nativeSurfaceDestroyed();
        if (glSurface != null) {
            try { glSurface.release(); } catch (Throwable ignored) {}
            glSurface = null;
        }
        boundTexture = null;
    }

    private void ensureSurfaceActive() {
        if (textureView != null && textureView.isAvailable()) {
            SurfaceTexture st = textureView.getSurfaceTexture();
            if (st != null && (st != boundTexture || glSurface == null || !glSurface.isValid())) {
                attachSurfaceTexture(st);
            } else {
                nativeSurfaceResized(bottomInsetPx);
            }
        }
    }

    private int defaultNavBarPx() {
        int resId = getResources().getIdentifier("navigation_bar_height", "dimen", "android");
        int px = resId > 0 ? getResources().getDimensionPixelSize(resId) : 0;
        int minPx = Math.round(48f * getResources().getDisplayMetrics().density);
        return Math.max(px, minPx);
    }

    @Override
    public View onCreateInputView() {
        float density = getResources().getDisplayMetrics().density;
        bottomInsetPx = Math.max(bottomInsetPx, defaultNavBarPx());
        int heightPx = nativeComputeHeight(getFilesDir().getAbsolutePath(), density, bottomInsetPx);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                int nav = Math.max(
                        insets.getInsets(WindowInsets.Type.navigationBars()).bottom,
                        defaultNavBarPx()
                );
                if (nav != bottomInsetPx) {
                    bottomInsetPx = nav;
                    updateSurfaceHeight();
                }
            }
            return v.onApplyWindowInsets(insets);
        });

        textureView = new TextureView(this) {
            @Override
            public boolean onTouchEvent(MotionEvent ev) {
                int action = ev.getActionMasked();
                switch (action) {
                    case MotionEvent.ACTION_DOWN:
                    case MotionEvent.ACTION_POINTER_DOWN: {
                        int idx = ev.getActionIndex();
                        nativeTouch(ev.getPointerId(idx), 0, ev.getX(idx), ev.getY(idx));
                        return true;
                    }
                    case MotionEvent.ACTION_MOVE: {
                        int count = ev.getPointerCount();
                        for (int i = 0; i < count; i++) {
                            nativeTouch(ev.getPointerId(i), 1, ev.getX(i), ev.getY(i));
                        }
                        return true;
                    }
                    case MotionEvent.ACTION_UP:
                    case MotionEvent.ACTION_POINTER_UP: {
                        int idx = ev.getActionIndex();
                        nativeTouch(ev.getPointerId(idx), 2, ev.getX(idx), ev.getY(idx));
                        return true;
                    }
                    case MotionEvent.ACTION_CANCEL: {
                        int count = ev.getPointerCount();
                        for (int i = 0; i < count; i++) {
                            nativeTouch(ev.getPointerId(i), 3, ev.getX(i), ev.getY(i));
                        }
                        return true;
                    }
                }
                return super.onTouchEvent(ev);
            }
        };
        textureView.setOpaque(true);
        textureView.setLayoutParams(new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, heightPx));
        textureView.setSurfaceTextureListener(new TextureView.SurfaceTextureListener() {
            @Override
            public void onSurfaceTextureAvailable(SurfaceTexture st, int width, int height) {
                attachSurfaceTexture(st);
            }
            @Override
            public void onSurfaceTextureSizeChanged(SurfaceTexture st, int width, int height) {
                if (st != boundTexture || glSurface == null || !glSurface.isValid()) {
                    attachSurfaceTexture(st);
                } else {
                    nativeSurfaceResized(bottomInsetPx);
                }
            }
            @Override
            public boolean onSurfaceTextureDestroyed(SurfaceTexture st) {
                detachSurface();
                return true;
            }
            @Override
            public void onSurfaceTextureUpdated(SurfaceTexture st) {}
        });
        root.addView(textureView);
        return root;
    }

    private void updateSurfaceHeight() {
        if (textureView == null) return;
        float density = getResources().getDisplayMetrics().density;
        int heightPx = nativeComputeHeight(getFilesDir().getAbsolutePath(), density, bottomInsetPx);
        ViewGroup.LayoutParams lp = textureView.getLayoutParams();
        if (lp != null && lp.height != heightPx) {
            lp.height = heightPx;
            textureView.setLayoutParams(lp);
        }
    }

    @Override
    public void onWindowShown() {
        super.onWindowShown();
        updateSurfaceHeight();
        ensureSurfaceActive();
    }

    @Override
    public void onWindowHidden() {
        super.onWindowHidden();
        nativeWindowHidden();
    }

    @Override
    public boolean onEvaluateFullscreenMode() {
        // Never cover the app with Android's white fullscreen extract box on unfolded / landscape screens.
        return false;
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        bottomInsetPx = defaultNavBarPx();
        updateSurfaceHeight();
    }

    @Override
    public void onStartInputView(EditorInfo info, boolean restarting) {
        super.onStartInputView(info, restarting);
        if (!initialized) {
            float density = getResources().getDisplayMetrics().density;
            nativeInit(this, getFilesDir().getAbsolutePath(), density);
            initialized = true;
        }
        updateSurfaceHeight();
        ensureSurfaceActive();
        capturePrimaryClip();

        int action = 0;
        int inputFlags = 0;
        boolean sensitiveField = false;
        if (info != null) {
            boolean noEnterAction = (info.imeOptions & EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0;
            boolean multiLine = (info.inputType & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
            if (!noEnterAction && !multiLine) {
                action = info.imeOptions & EditorInfo.IME_MASK_ACTION;
            }

            int inputClass = info.inputType & InputType.TYPE_MASK_CLASS;
            int variation = info.inputType & InputType.TYPE_MASK_VARIATION;

            boolean isTextPassword = inputClass == InputType.TYPE_CLASS_TEXT && (
                    variation == InputType.TYPE_TEXT_VARIATION_PASSWORD
                    || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                    || variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
            );
            boolean isNumberPassword = inputClass == InputType.TYPE_CLASS_NUMBER
                    && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD;
            boolean noPersonalizedLearning =
                    (info.imeOptions & EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0;

            if (isTextPassword || isNumberPassword) {
                sensitiveField = true;
                inputFlags |= INPUT_FLAG_NO_LEARNING | INPUT_FLAG_NO_SUGGESTIONS | INPUT_FLAG_NO_AUTO_CAP;
            }
            if (noPersonalizedLearning) {
                sensitiveField = true;
                inputFlags |= INPUT_FLAG_NO_LEARNING;
            }
            if (inputClass == InputType.TYPE_CLASS_TEXT) {
                if ((info.inputType & InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS) != 0) {
                    inputFlags |= INPUT_FLAG_NO_SUGGESTIONS;
                }
                if (variation == InputType.TYPE_TEXT_VARIATION_URI
                        || variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                        || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS) {
                    inputFlags |= INPUT_FLAG_NO_SUGGESTIONS | INPUT_FLAG_NO_AUTO_CAP;
                }
            }
            if (inputClass == InputType.TYPE_CLASS_NUMBER
                    || inputClass == InputType.TYPE_CLASS_PHONE
                    || inputClass == InputType.TYPE_CLASS_DATETIME) {
                inputFlags |= INPUT_FLAG_NUMERIC | INPUT_FLAG_NO_SUGGESTIONS | INPUT_FLAG_NO_AUTO_CAP;
            }
        }
        String before = "";
        if (!sensitiveField && (inputFlags & INPUT_FLAG_NO_SUGGESTIONS) == 0) {
            InputConnection ic = getCurrentInputConnection();
            if (ic != null) {
                CharSequence cs = ic.getTextBeforeCursor(80, 0);
                if (cs != null) before = cs.toString();
            }
        }
        nativeStartInput(action, inputFlags, before);
    }

    @Override
    public void onUpdateSelection(int oldSelStart, int oldSelEnd, int newSelStart, int newSelEnd,
                                  int candidatesStart, int candidatesEnd) {
        super.onUpdateSelection(oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd);
    }

    private void capturePrimaryClip() {
        if (clipboard == null) return;
        try {
            if (!clipboard.hasPrimaryClip()) return;
            ClipData cd = clipboard.getPrimaryClip();
            if (cd != null && cd.getItemCount() > 0) {
                ClipDescription desc = cd.getDescription();
                if (desc != null && desc.getExtras() != null
                        && desc.getExtras().getBoolean(EXTRA_IS_SENSITIVE, false)) {
                    return;
                }
                CharSequence txt = cd.getItemAt(0).coerceToText(this);
                if (txt != null && txt.length() > 0) {
                    nativeClipboardChanged(txt.toString());
                }
            }
        } catch (RuntimeException ignored) {}
    }

    // --- Callbacks invoked from Rust's ime-gl thread ---

    public void onCommitText(String text) {
        main.post(() -> {
            InputConnection ic = getCurrentInputConnection();
            if (ic != null) ic.commitText(text, 1);
        });
    }

    public void onDeleteChars(int count) {
        main.post(() -> {
            InputConnection ic = getCurrentInputConnection();
            if (ic == null) return;
            CharSequence sel = ic.getSelectedText(0);
            if (sel != null && sel.length() > 0) {
                ic.commitText("", 1);
                return;
            }
            CharSequence before = ic.getTextBeforeCursor(Math.max(16, count * 4), 0);
            if (before == null || before.length() == 0) {
                sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL);
                return;
            }
            String s = before.toString();
            BreakIterator bi = BreakIterator.getCharacterInstance();
            bi.setText(s);
            int end = s.length();
            int pos = end;
            for (int i = 0; i < count && pos > 0; i++) {
                int prev = bi.preceding(pos);
                if (prev == BreakIterator.DONE) break;
                pos = prev;
            }
            int del = end - pos;
            if (del > 0) ic.deleteSurroundingText(del, 0);
        });
    }

    public void onDeleteWord() {
        main.post(() -> {
            InputConnection ic = getCurrentInputConnection();
            if (ic == null) return;
            CharSequence sel = ic.getSelectedText(0);
            if (sel != null && sel.length() > 0) {
                ic.commitText("", 1);
                return;
            }
            CharSequence before = ic.getTextBeforeCursor(64, 0);
            if (before == null || before.length() == 0) return;
            String s = before.toString();
            int i = s.length();
            while (i > 0 && Character.isWhitespace(s.charAt(i - 1))) i--;
            while (i > 0 && !Character.isWhitespace(s.charAt(i - 1))) i--;
            int del = s.length() - i;
            if (del > 0) ic.deleteSurroundingText(del, 0);
        });
    }

    public void onMoveCursor(int delta) {
        main.post(() -> {
            int key = delta < 0 ? KeyEvent.KEYCODE_DPAD_LEFT : KeyEvent.KEYCODE_DPAD_RIGHT;
            int steps = Math.min(Math.abs(delta), 16);
            for (int i = 0; i < steps; i++) {
                sendDownUpKeyEvents(key);
            }
        });
    }

    public void onEnterAction() {
        main.post(() -> {
            InputConnection ic = getCurrentInputConnection();
            EditorInfo info = getCurrentInputEditorInfo();
            if (ic != null && info != null) {
                int action = info.imeOptions & EditorInfo.IME_MASK_ACTION;
                boolean noEnter = (info.imeOptions & EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0;
                boolean multi = (info.inputType & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
                if (!noEnter && !multi && action != EditorInfo.IME_ACTION_NONE && action != EditorInfo.IME_ACTION_UNSPECIFIED) {
                    if (ic.performEditorAction(action)) return;
                }
            }
            sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER);
        });
    }

    public void onContextAction(int kind) {
        main.post(() -> {
            InputConnection ic = getCurrentInputConnection();
            if (ic == null) return;
            if (kind == 0) {
                ic.performContextMenuAction(android.R.id.copy);
                main.postDelayed(this::capturePrimaryClip, 80);
            } else if (kind == 1) {
                ic.performContextMenuAction(android.R.id.cut);
                main.postDelayed(this::capturePrimaryClip, 80);
            } else if (kind == 2) {
                ic.performContextMenuAction(android.R.id.paste);
            }
        });
    }

    public void onVibrate() {
        try {
            Vibrator v = vibrator;
            if (v != null && v.hasVibrator()) {
                v.vibrate(VibrationEffect.createOneShot(14, 150));
            }
        } catch (RuntimeException ignored) {}
    }

    public void onKeySound(int kind) {
        try {
            AudioManager am = audioManager;
            if (am == null || am.getRingerMode() != AudioManager.RINGER_MODE_NORMAL) return;
            int fx;
            switch (kind) {
                case 1: fx = AudioManager.FX_KEYPRESS_SPACEBAR; break;
                case 2: fx = AudioManager.FX_KEYPRESS_DELETE; break;
                case 3: fx = AudioManager.FX_KEYPRESS_RETURN; break;
                default: fx = AudioManager.FX_KEYPRESS_STANDARD; break;
            }
            am.playSoundEffect(fx, -1f);
        } catch (RuntimeException ignored) {}
    }

    public void onOpenSettings() {
        main.post(() -> {
            try {
                Intent i = new Intent(this, SettingsActivity.class);
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                startActivity(i);
            } catch (RuntimeException ignored) {}
        });
    }

    /** Rasterize any Unicode color emoji via Android's native NotoColorEmoji into premultiplied RGBA. */
    public byte[] rasterizeEmoji(String emoji, int size) {
        Bitmap b = null;
        try {
            b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
            Canvas c = new Canvas(b);
            Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
            p.setTextAlign(Paint.Align.CENTER);
            p.setColor(Color.WHITE);
            p.setTextSize(size * 0.76f);
            Paint.FontMetrics fm = p.getFontMetrics();
            float y = size * 0.5f - (fm.ascent + fm.descent) * 0.5f;
            c.drawText(emoji, size * 0.5f, y, p);
            ByteBuffer buf = ByteBuffer.allocate(size * size * 4);
            b.copyPixelsToBuffer(buf);
            return buf.array();
        } catch (Exception | OutOfMemoryError e) {
            return null;
        } finally {
            if (b != null) b.recycle();
        }
    }

    public static native void nativeInit(HoloImeService service, String dataDir, float density);
    public static native int nativeComputeHeight(String dataDir, float density, int bottomInset);
    public static native void nativeSurfaceReady(Surface surface, int bottomInset);
    public static native void nativeSurfaceResized(int bottomInset);
    public static native void nativeSurfaceDestroyed();
    public static native void nativeWindowHidden();
    public static native void nativeStartInput(int imeAction, int inputFlags, String beforeCursor);
    public static native void nativeTouch(int pointerId, int kind, float x, float y);
    public static native void nativeClipboardChanged(String text);
    public static native void nativeReloadSettings();
    public static native void nativeClearDict();
    public static native void nativeClearClips();
}
