package app.upass;

import android.app.Activity;
import android.app.Application;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.view.WindowManager;
import java.security.*;
import java.security.spec.MGF1ParameterSpec;
import java.util.Arrays;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import javax.crypto.Cipher;
import javax.crypto.spec.OAEPParameterSpec;
import javax.crypto.spec.PSource;

/** Installed by package-android. The Rust UI calls unwrap on a worker thread. */
public final class BioApp extends Application implements Application.ActivityLifecycleCallbacks {
    private volatile Activity foreground;
    private native void attach();
    public void onCreate() {
        super.onCreate(); System.loadLibrary("nsh"); attach(); registerActivityLifecycleCallbacks(this);
    }
    public void onActivityCreated(Activity a, Bundle state) { a.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE); }
    public void onActivityResumed(Activity a) { foreground = a; }
    public void onActivityPaused(Activity a) { if (foreground == a) foreground = null; }
    public void onActivityStarted(Activity a) {} public void onActivityStopped(Activity a) {}
    public void onActivitySaveInstanceState(Activity a, Bundle s) {} public void onActivityDestroyed(Activity a) {}
    private static final int STRONG = BiometricManager.Authenticators.BIOMETRIC_STRONG;
    public boolean available() {
        return getSystemService(BiometricManager.class).canAuthenticate(STRONG) == BiometricManager.BIOMETRIC_SUCCESS;
    }
    private KeyStore store() throws Exception { KeyStore ks = KeyStore.getInstance("AndroidKeyStore"); ks.load(null); return ks; }
    public void revoke(String alias) throws Exception { store().deleteEntry(alias); }
    private Cipher cipher(int mode, Key key) throws Exception {
        Cipher c = Cipher.getInstance("RSA/ECB/OAEPPadding");
        c.init(mode, key, new OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT)); return c;
    }
    public byte[] wrap(String alias, byte[] key) throws Exception {
        try {
            if (!available() || key.length != 32) return null;
            KeyPairGenerator gen = KeyPairGenerator.getInstance("RSA", "AndroidKeyStore");
            gen.initialize(new KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_DECRYPT)
                .setKeySize(2048).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_RSA_OAEP)
                .setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA1)
                .setUserAuthenticationRequired(true).setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
                .setInvalidatedByBiometricEnrollment(true).build());
            KeyPair pair = gen.generateKeyPair();
            // Use the unrestricted public representation for encryption. Only the keystore can decrypt.
            PublicKey pub = KeyFactory.getInstance("RSA").generatePublic(new java.security.spec.X509EncodedKeySpec(pair.getPublic().getEncoded()));
            return cipher(Cipher.ENCRYPT_MODE, pub).doFinal(key);
        } finally { Arrays.fill(key, (byte)0); }
    }
    public byte[] unwrap(String alias, byte[] wrapped) throws Exception {
        Activity a = foreground; if (a == null || wrapped.length != 256) return null;
        Cipher c = cipher(Cipher.DECRYPT_MODE, store().getKey(alias, null));
        CompletableFuture<byte[]> result = new CompletableFuture<>();
        CancellationSignal cancel = new CancellationSignal();
        a.runOnUiThread(() -> {
            try {
                if (foreground != a || cancel.isCanceled()) { result.complete(null); return; }
                BiometricPrompt prompt = new BiometricPrompt.Builder(a).setTitle("解锁 Upass 保管库")
                    .setAllowedAuthenticators(STRONG).setNegativeButton("取消", getMainExecutor(), (d,i)->result.complete(null)).build();
                prompt.authenticate(new BiometricPrompt.CryptoObject(c), cancel, getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
                    public void onAuthenticationError(int code, CharSequence text) { result.complete(null); }
                    public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult ok) {
                        try { result.complete(ok.getCryptoObject().getCipher().doFinal(wrapped)); }
                        catch (Exception e) { result.complete(null); }
                    }
                });
            } catch (RuntimeException e) { result.complete(null); }
        });
        try { return result.get(90, TimeUnit.SECONDS); } finally { cancel.cancel(); }
    }
}
