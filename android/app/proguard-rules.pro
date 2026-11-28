-keep class dev.keyboardrs.app.HoloImeService {
    public void onCommitText(java.lang.String);
    public void onDeleteChars(int);
    public void onDeleteWord();
    public void onMoveCursor(int);
    public void onEnterAction();
    public void onContextAction(int);
    public void onVibrate();
    public void onKeySound(int);
    public void onOpenSettings();
    public byte[] rasterizeEmoji(java.lang.String, int);
    public static native *;
}
-keep class dev.keyboardrs.app.SettingsActivity { *; }
