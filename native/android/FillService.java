package app.upass;

import android.app.PendingIntent;
import android.app.assist.AssistStructure;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.os.CancellationSignal;
import android.os.SystemClock;
import android.service.autofill.*;
import android.view.View;
import android.view.autofill.AutofillId;
import android.widget.RemoteViews;
import java.security.MessageDigest;
import java.util.ArrayDeque;
import java.util.List;
import java.util.UUID;

/** Native app forms only. The system sees a locked suggestion until the user authenticates. */
public final class FillService extends AutofillService {
    static final class Request {
        final String id=UUID.randomUUID().toString(), pkg, binding;
        final AutofillId user, pass;
        final long until=SystemClock.elapsedRealtime()+120000;
        Request(String pkg,String binding,AutofillId user,AutofillId pass){this.pkg=pkg;this.binding=binding;this.user=user;this.pass=pass;}
        boolean live(){return SystemClock.elapsedRealtime()<until;}
    }
    // One expiring, single-use request. No credentials, Activity or AssistStructure retained.
    private static Request pending;
    static synchronized Request take(String id){Request r=pending;if(r==null || !r.id.equals(id))return null;pending=null;return r.live()?r:null;}
    private static synchronized void offer(Request r){pending=r;}
    static String binding(Context c,String pkg) throws Exception {
        PackageInfo info=c.getPackageManager().getPackageInfo(pkg,PackageManager.GET_SIGNING_CERTIFICATES);
        if(info.signingInfo==null)throw new IllegalStateException();
        Signature[] certs=info.signingInfo.getApkContentsSigners();
        if(certs==null || certs.length!=1)throw new IllegalStateException();
        StringBuilder b=new StringBuilder(pkg).append('#');
        for(byte v:MessageDigest.getInstance("SHA-256").digest(certs[0].toByteArray()))b.append("0123456789abcdef".charAt((v&255)>>4)).append("0123456789abcdef".charAt(v&15));
        return b.toString();
    }
    static RemoteViews label(Context c,String text){RemoteViews v=new RemoteViews(c.getPackageName(),android.R.layout.simple_list_item_1);v.setTextViewText(android.R.id.text1,text);return v;}
    @Override public void onFillRequest(FillRequest req,CancellationSignal cancel,FillCallback cb){
        FillResponse response=null;
        try {
            List<FillContext> contexts=req.getFillContexts();AssistStructure s=contexts.get(contexts.size()-1).getStructure();
            String pkg=s.getActivityComponent().getPackageName();
            if(pkg.equals(getPackageName()) || s.getWindowNodeCount()!=1){cb.onSuccess(null);return;}
            AutofillId user=null,pass=null;ArrayDeque<AssistStructure.ViewNode> queue=new ArrayDeque<>();queue.push(s.getWindowNodeAt(0).getRootViewNode());
            int visited=0;
            while(!queue.isEmpty()){
                AssistStructure.ViewNode n=queue.pop();
                if(++visited>1500 || cancel.isCanceled() || n.getWebDomain()!=null || n.getHtmlInfo()!=null || "android.webkit.WebView".equals(n.getClassName())){cb.onSuccess(null);return;}
                if(!n.isEnabled() || n.getVisibility()!=View.VISIBLE)continue;
                if(n.getAutofillType()==View.AUTOFILL_TYPE_TEXT && n.getAutofillId()!=null && n.getAutofillHints()!=null){
                    for(String h:n.getAutofillHints()){
                        if("newPassword".equals(h)){cb.onSuccess(null);return;}
                        if(View.AUTOFILL_HINT_PASSWORD.equals(h)){if(pass!=null){cb.onSuccess(null);return;}pass=n.getAutofillId();}
                        if(View.AUTOFILL_HINT_USERNAME.equals(h)||View.AUTOFILL_HINT_EMAIL_ADDRESS.equals(h)){if(user!=null && !user.equals(n.getAutofillId())){cb.onSuccess(null);return;}user=n.getAutofillId();}
                    }
                }
                if(n.getChildCount()+queue.size()>1500){cb.onSuccess(null);return;}
                for(int j=0;j<n.getChildCount();j++)queue.push(n.getChildAt(j));
            }
            if(pass!=null && !pass.equals(user)){
                Request r=new Request(pkg,binding(this,pkg),user,pass);
                Intent i=new Intent(this,FillActivity.class).setAction(r.id);
                PendingIntent pi=PendingIntent.getActivity(this,0,i,PendingIntent.FLAG_ONE_SHOT | PendingIntent.FLAG_IMMUTABLE);
                Dataset.Builder locked=new Dataset.Builder(label(this,"Upass · 验证并填充 / Unlock to fill"));
                locked.setValue(pass,null);if(user!=null)locked.setValue(user,null);locked.setAuthentication(pi.getIntentSender());
                response=new FillResponse.Builder().addDataset(locked.build()).build();offer(r);
            }
        }catch(Exception ignored){/* Unavailable package visibility or unsupported form: fail closed. */}
        cb.onSuccess(cancel.isCanceled()?null:response);
    }
    @Override public void onSaveRequest(SaveRequest r,SaveCallback cb){cb.onFailure("Upass: not supported");}
}
