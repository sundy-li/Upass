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
    public String scanPair() throws Exception { return PairCamera.scan(foreground); }
    private native void attach();
    public void onCreate() {
        super.onCreate(); System.loadLibrary("nsh"); attach(); registerActivityLifecycleCallbacks(this);
    }
    public void onActivityCreated(Activity a, Bundle state) { a.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE); }
    public void onActivityResumed(Activity a) { foreground = a; }
    public void onActivityPaused(Activity a) { if (foreground == a) foreground = null; }
    public void onActivityStarted(Activity a) {} public void onActivityStopped(Activity a) {}
    public void onActivitySaveInstanceState(Activity a, Bundle s) {} public void onActivityDestroyed(Activity a) {}
    // One user-selected document, scoped to operation and vault. No file content or key
    // survives locking; process death discards the selection. Never request storage permission.
    private String docVault; private int docOp; private android.net.Uri document;
    public synchronized int documentReady(String vault) { return document != null && vault.equals(docVault) ? docOp : 0; }
    public synchronized void clearDocument() { document=null; docVault=null; docOp=0; }
    public void chooseDocument(String vault, int op) {
        Activity a=foreground; if(a==null || op<1 || op>4) throw new IllegalStateException();
        a.runOnUiThread(() -> {
            clearDocument();
            Documents f=new Documents(); Bundle args=new Bundle(); args.putString("vault",vault); args.putInt("op",op); f.setArguments(args);
            a.getFragmentManager().beginTransaction().add(f,"upass.document").commitNow();
            android.content.Intent i=new android.content.Intent(op<=2 ? android.content.Intent.ACTION_OPEN_DOCUMENT : android.content.Intent.ACTION_CREATE_DOCUMENT);
            i.addCategory(android.content.Intent.CATEGORY_OPENABLE); i.setType(op==4 ? "application/json" : op==3 ? "application/octet-stream" : "*/*");
            if(op>=3) i.putExtra(android.content.Intent.EXTRA_TITLE, op==4 ? "Upass-UNENCRYPTED.json" : "Upass-backup.upass");
            f.startActivityForResult(i,1);
        });
    }
    @SuppressWarnings("deprecation") public static final class Documents extends android.app.Fragment {
        @Override public void onActivityResult(int code,int result,android.content.Intent data) {
            BioApp app=(BioApp)getActivity().getApplication();
            if(code==1 && result==Activity.RESULT_OK && data!=null && data.getData()!=null && "content".equals(data.getData().getScheme())) {
                synchronized(app){ app.docVault=getArguments().getString("vault"); app.docOp=getArguments().getInt("op"); app.document=data.getData(); }
            }
            getFragmentManager().beginTransaction().remove(this).commitAllowingStateLoss();
        }
    }
    private synchronized android.net.Uri take(String vault,int op) {
        if(documentReady(vault)!=op) throw new IllegalStateException(); android.net.Uri uri=document; clearDocument(); return uri;
    }
    public byte[] readDocument(String vault,int op) throws Exception {
        if(op!=1 && op!=2) throw new IllegalArgumentException();
        int limit=op==1 ? 16<<20 : 64<<20;
        try(java.io.InputStream in=getContentResolver().openInputStream(take(vault,op)); java.io.ByteArrayOutputStream out=new java.io.ByteArrayOutputStream()) {
            byte[] buf=new byte[16384]; int n; while((n=in.read(buf))!=-1){ if(out.size()+n>limit) throw new java.io.IOException(); out.write(buf,0,n); } return out.toByteArray();
        }
    }
    public void writeDocument(String vault,int op,byte[] bytes) throws Exception {
        if(op!=3 && op!=4) throw new IllegalArgumentException();
        try(java.io.OutputStream out=getContentResolver().openOutputStream(take(vault,op),"wt")){ out.write(bytes); } finally {Arrays.fill(bytes,(byte)0);}
    }
    private static final int STRONG = BiometricManager.Authenticators.BIOMETRIC_STRONG;
    public boolean available() {
        return getSystemService(BiometricManager.class).canAuthenticate(STRONG) == BiometricManager.BIOMETRIC_SUCCESS;
    }
    private KeyStore store() throws Exception { KeyStore ks = KeyStore.getInstance("AndroidKeyStore"); ks.load(null); return ks; }
    public void revoke(String alias) throws Exception { store().deleteEntry(alias); }
    private Cipher cipher(int mode, Key key) throws Exception {
        Cipher c = Cipher.getInstance("RSA/ECB/OAEPWithSHA-256AndMGF1Padding");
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
