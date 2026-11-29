package dev.keyboardrs.app;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.Map;

/** Dark Holo (Android 4) companion setup & settings screen for Holo Keyboard. */
public class SettingsActivity extends Activity {
    static { System.loadLibrary("keyboard"); }

    private static final String[] ACCENTS = { "blue", "purple", "green", "orange" };
    private static final String[] ACCENT_LABELS = { "Holo blue", "Purple", "Green", "Orange" };
    private static final int[] ACCENT_COLORS = { 0xFF33B5E5, 0xFFAA66CC, 0xFF99CC00, 0xFFFFBB33 };
    private static final String[] HEIGHTS = { "compact", "normal", "tall" };
    private static final String[] HEIGHT_LABELS = { "Compact", "Normal", "Tall" };

    private final Map<String, String> prefs = new LinkedHashMap<>();
    private LinearLayout list;
    private EditText testBox;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        loadSettings();
        buildUi();
    }

    private int accentColor() {
        String a = prefs.getOrDefault("accent", "blue");
        for (int i = 0; i < ACCENTS.length; i++) {
            if (ACCENTS[i].equals(a)) return ACCENT_COLORS[i];
        }
        return ACCENT_COLORS[0];
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private void buildUi() {
        int accent = accentColor();
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(Color.BLACK);
        scroll.setFitsSystemWindows(true);

        list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(dp(16), dp(14), dp(16), dp(24));
        scroll.addView(list, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Holo Header
        TextView title = new TextView(this);
        title.setText("Holo Keyboard");
        title.setTextColor(Color.WHITE);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 22);
        title.setTypeface(Typeface.create("sans-serif-light", Typeface.NORMAL));
        list.addView(title);

        TextView sub = new TextView(this);
        sub.setText("100% local · Zero network permissions · Rust + OpenGL ES 3.0");
        sub.setTextColor(0xFF9E9E9E);
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        sub.setPadding(0, dp(2), 0, dp(12));
        list.addView(sub);

        View rule = new View(this);
        rule.setBackgroundColor(accent);
        list.addView(rule, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(2)));

        // Setup section
        addSection("SETUP", accent);
        addActionRow("1. Enable Holo Keyboard", "Open Android keyboard settings", accent, () -> {
            try { startActivity(new Intent(Settings.ACTION_INPUT_METHOD_SETTINGS)); } catch (RuntimeException ignored) {}
        });
        addActionRow("2. Switch to Holo Keyboard", "Pick Holo Keyboard as your active input method", accent, () -> {
            InputMethodManager imm = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
            if (imm != null) imm.showInputMethodPicker();
        });

        // Live Test Box
        addSection("TEST TYPING", accent);
        testBox = new EditText(this);
        testBox.setHint("Tap here to test Holo Keyboard, long-press q–p for 1–0, CLIP & emoji...");
        testBox.setHintTextColor(0xFF777777);
        testBox.setTextColor(Color.WHITE);
        testBox.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        testBox.setBackgroundColor(0xFF111111);
        testBox.setPadding(dp(12), dp(12), dp(12), dp(12));
        LinearLayout.LayoutParams tp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tp.topMargin = dp(6);
        tp.bottomMargin = dp(8);
        list.addView(testBox, tp);

        // Appearance & Typing
        addSection("APPEARANCE & TYPING", accent);
        addActionRow("Accent colour", accentLabel(), accent, () -> {
            int idx = indexOf(ACCENTS, prefs.getOrDefault("accent", "blue"));
            prefs.put("accent", ACCENTS[(idx + 1) % ACCENTS.length]);
            saveAndRebuild();
        });
        addActionRow("Keyboard height", heightLabel(), accent, () -> {
            int idx = indexOf(HEIGHTS, prefs.getOrDefault("height", "normal"));
            prefs.put("height", HEIGHTS[(idx + 1) % HEIGHTS.length]);
            saveAndRebuild();
        });
        addToggleRow("Dedicated number row", "Show 1–0 row above letters (off by default, Gboard-style)", "number_row", false, accent);
        addToggleRow("Split on wide screens", "Ergonomic split thumb keyboard when unfolded or on tablets", "split_wide", true, accent);
        addToggleRow("Swipe to type", "Glide across letters to type words (100% offline)", "glide_typing", true, accent);
        addToggleRow("Vibration on keypress", "Tactile haptic feedback when typing", "haptics", true, accent);
        addToggleRow("Sound on keypress", "System keypress audio (respects silent mode)", "sound", true, accent);
        addToggleRow("Auto-capitalization", "Capitalize first letter of each sentence", "auto_cap", true, accent);
        addToggleRow("Double-space period", "Double-tap space to insert \". \"", "double_space_period", true, accent);
        addToggleRow("Key popups", "Show floating Holo preview above pressed keys", "key_popups", true, accent);
        addToggleRow("Spacebar cursor swipe", "Slide left/right on spacebar to move text cursor", "cursor_swipe", true, accent);

        // Local Privacy Data
        addSection("LOCAL DATA (ON-DEVICE ONLY)", accent);
        addActionRow("Clear learned words", "Erase all previously used words from local dictionary", 0xFFFF6B6B, () -> {
            HoloImeService.nativeClearDict();
            Toast.makeText(this, "Local word history cleared", Toast.LENGTH_SHORT).show();
        });
        addActionRow("Clear clipboard history", "Erase all saved local clipboard items", 0xFFFF6B6B, () -> {
            HoloImeService.nativeClearClips();
            Toast.makeText(this, "Local clipboard cleared", Toast.LENGTH_SHORT).show();
        });

        // Updates (keeps zero INTERNET permission by opening GitHub Releases in browser)
        addSection("UPDATES", accent);
        String ver = "0.2.2";
        try {
            String v = getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
            if (v != null && !v.isEmpty()) ver = v;
        } catch (Exception ignored) {}
        addActionRow("Check for updates", "Holo Keyboard v" + ver + " · Open GitHub Releases in browser (zero network permission)", accent, () -> {
            try {
                Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/adiirfan/keyboard-rs/releases/latest"));
                startActivity(i);
            } catch (RuntimeException e) {
                Toast.makeText(this, "No browser found to open GitHub Releases", Toast.LENGTH_SHORT).show();
            }
        });

        setContentView(scroll);
    }

    private void addSection(String label, int accent) {
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextColor(accent);
        tv.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        tv.setTypeface(Typeface.DEFAULT_BOLD);
        tv.setPadding(0, dp(18), 0, dp(4));
        list.addView(tv);

        View line = new View(this);
        line.setBackgroundColor(accent);
        list.addView(line, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));
    }

    private void addActionRow(String title, String sub, int badgeColor, Runnable onClick) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.VERTICAL);
        row.setPadding(dp(4), dp(12), dp(4), dp(12));
        row.setOnClickListener(v -> onClick.run());

        TextView t = new TextView(this);
        t.setText(title);
        t.setTextColor(Color.WHITE);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15.5f);
        row.addView(t);

        TextView s = new TextView(this);
        s.setText(sub);
        s.setTextColor(badgeColor == 0xFFFF6B6B ? 0xFF9E9E9E : badgeColor);
        s.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        row.addView(s);

        list.addView(row);
        View div = new View(this);
        div.setBackgroundColor(0xFF262626);
        list.addView(div, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));
    }

    private void addToggleRow(String title, String sub, String key, boolean def, int accent) {
        boolean on = "on".equals(prefs.getOrDefault(key, def ? "on" : "off"));
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(4), dp(12), dp(4), dp(12));
        row.setOnClickListener(v -> {
            prefs.put(key, on ? "off" : "on");
            saveAndRebuild();
        });

        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        TextView t = new TextView(this);
        t.setText(title);
        t.setTextColor(Color.WHITE);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15.5f);
        col.addView(t);

        TextView s = new TextView(this);
        s.setText(sub);
        s.setTextColor(0xFF9E9E9E);
        s.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        col.addView(s);

        row.addView(col, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        TextView box = new TextView(this);
        box.setText(on ? "ON" : "OFF");
        box.setTextColor(on ? Color.BLACK : 0xFF9E9E9E);
        box.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        box.setTypeface(Typeface.DEFAULT_BOLD);
        box.setGravity(Gravity.CENTER);
        GradientDrawable bg = new GradientDrawable();
        bg.setCornerRadius(dp(2));
        bg.setColor(on ? accent : 0xFF1A1A1A);
        bg.setStroke(dp(1), on ? accent : 0xFF555555);
        box.setBackground(bg);
        LinearLayout.LayoutParams bp = new LinearLayout.LayoutParams(dp(44), dp(26));
        bp.leftMargin = dp(10);
        row.addView(box, bp);

        list.addView(row);
        View div = new View(this);
        div.setBackgroundColor(0xFF262626);
        list.addView(div, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));
    }

    private String accentLabel() {
        int i = indexOf(ACCENTS, prefs.getOrDefault("accent", "blue"));
        return ACCENT_LABELS[i >= 0 ? i : 0];
    }

    private String heightLabel() {
        int i = indexOf(HEIGHTS, prefs.getOrDefault("height", "normal"));
        return HEIGHT_LABELS[i >= 0 ? i : 1];
    }

    private static int indexOf(String[] arr, String val) {
        for (int i = 0; i < arr.length; i++) if (arr[i].equals(val)) return i;
        return 0;
    }

    private void loadSettings() {
        prefs.clear();
        prefs.put("accent", "blue");
        prefs.put("height", "normal");
        prefs.put("number_row", "off");
        prefs.put("split_wide", "on");
        prefs.put("glide_typing", "on");
        prefs.put("haptics", "on");
        prefs.put("sound", "on");
        prefs.put("auto_cap", "on");
        prefs.put("double_space_period", "on");
        prefs.put("key_popups", "on");
        prefs.put("cursor_swipe", "on");
        File f = new File(getFilesDir(), "settings.txt");
        if (!f.exists()) return;
        try (FileInputStream in = new FileInputStream(f)) {
            byte[] buf = new byte[(int) Math.min(f.length(), 16384)];
            int n = in.read(buf);
            if (n <= 0) return;
            String text = new String(buf, 0, n, StandardCharsets.UTF_8);
            for (String line : text.split("\n")) {
                String[] p = line.trim().split("\\s+");
                if (p.length == 3 && "set".equals(p[0])) prefs.put(p[1], p[2]);
            }
        } catch (Exception ignored) {}
    }

    private void saveAndRebuild() {
        StringBuilder sb = new StringBuilder();
        for (Map.Entry<String, String> e : prefs.entrySet()) {
            sb.append("set ").append(e.getKey()).append(' ').append(e.getValue()).append('\n');
        }
        try (FileOutputStream out = new FileOutputStream(new File(getFilesDir(), "settings.txt"))) {
            out.write(sb.toString().getBytes(StandardCharsets.UTF_8));
        } catch (Exception ignored) {}
        HoloImeService.nativeReloadSettings();
        String cur = testBox != null ? testBox.getText().toString() : "";
        buildUi();
        if (testBox != null && !cur.isEmpty()) testBox.setText(cur);
    }
}
