package app.upass;

import android.Manifest;
import android.app.Activity;
import android.app.Dialog;
import android.app.DialogFragment;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.hardware.Camera;
import android.os.Bundle;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.WindowManager;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** In-process camera only. Frames are never saved, transmitted or sent to a scanner app. */
@SuppressWarnings("deprecation")
public final class PairCamera extends DialogFragment implements SurfaceHolder.Callback {
    private final CountDownLatch done = new CountDownLatch(1);
    private volatile String result;
    private Camera camera;
    private SurfaceView preview;
    private boolean requested, ready;
    private static native String decode(byte[] frame, int width, int height);

    static String scan(Activity host) throws InterruptedException {
        if (host == null) return null;
        PairCamera dialog = new PairCamera();
        host.runOnUiThread(() -> {
            if (host.isFinishing() || host.isDestroyed()) {dialog.done.countDown(); return;}
            try {dialog.show(host.getFragmentManager(), "upass-pair-camera");}
            catch (RuntimeException e) {dialog.done.countDown();}
        });
        if (!dialog.done.await(90, TimeUnit.SECONDS)) host.runOnUiThread(dialog::finish);
        return dialog.result;
    }
    @Override public Dialog onCreateDialog(Bundle state) {
        Dialog d = new Dialog(getActivity());
        d.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        d.setTitle("扫描 Upass 配对二维码");
        preview = new SurfaceView(getActivity());
        preview.setSecure(true);
        preview.getHolder().addCallback(this);
        int size = (int)(getResources().getDisplayMetrics().widthPixels * 0.88);
        d.setContentView(preview, new android.view.ViewGroup.LayoutParams(size,size));
        return d;
    }
    private void finish() {
        if (camera != null) { camera.release(); camera = null; }
        done.countDown();
        if (isAdded()) dismissAllowingStateLoss();
    }
    @Override public void onDismiss(android.content.DialogInterface d) { super.onDismiss(d); finish(); }
    @Override public void onStop() { finish(); super.onStop(); }
    @Override public void surfaceCreated(SurfaceHolder holder) {
        ready = true;
        if (getActivity().checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) start();
        else if (!requested) {requested = true; requestPermissions(new String[]{Manifest.permission.CAMERA}, 91);}
    }
    @Override public void onRequestPermissionsResult(int code, String[] names, int[] grants) {
        if (grants.length == 1 && grants[0] == PackageManager.PERMISSION_GRANTED) start(); else finish();
    }
    @Override public void surfaceChanged(SurfaceHolder h,int format,int w,int ht) {}
    @Override public void surfaceDestroyed(SurfaceHolder h) { ready = false; if (camera != null) finish(); }
    private void start() {
        if (!ready || camera != null || done.getCount()==0) return;
        try {
            camera = Camera.open();
            Camera.Parameters p = camera.getParameters();
            Camera.Size best = null;
            for (Camera.Size s : p.getSupportedPreviewSizes())
                if (s.width<=1280 && s.height<=960 && (best==null || s.width*s.height>best.width*best.height)) best=s;
            if (best == null) {finish();return;}
            p.setPreviewSize(best.width,best.height);
            p.setPreviewFormat(ImageFormat.NV21);
            if (p.getSupportedFocusModes().contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE)) p.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
            camera.setParameters(p);
            Camera.CameraInfo info = new Camera.CameraInfo();
            for (int i=0;i<Camera.getNumberOfCameras();i++) {Camera.getCameraInfo(i,info);if(info.facing==Camera.CameraInfo.CAMERA_FACING_BACK)break;}
            camera.setDisplayOrientation((info.orientation + 360 - getActivity().getWindowManager().getDefaultDisplay().getRotation()*90)%360);
            camera.setPreviewDisplay(preview.getHolder());
            camera.startPreview(); next();
        } catch (Exception e) {finish();}
    }
    private void next() {
        if (camera==null) return;
        camera.setOneShotPreviewCallback((frame,c) -> {
            if (c!=camera || frame==null) return;
            Camera.Size s=c.getParameters().getPreviewSize();
            new Thread(() -> {
                String text=decode(frame,s.width,s.height);
                preview.post(() -> {
                    if (camera!=c) return;
                    if (text!=null) {result=text;finish();} else preview.postDelayed(this::next,150);
                });
            },"UpassQR").start();
        });
    }
}
