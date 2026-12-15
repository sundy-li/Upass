package app.upass;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.service.autofill.Dataset;
import android.view.WindowManager;
import android.view.autofill.AutofillManager;
import android.view.autofill.AutofillValue;
import android.widget.*;
import java.io.File;

/** Only the immutable PendingIntent created by our service can enter this unexported Activity. */
public final class FillActivity extends Activity {
    private FillService.Request r;
    private boolean stopped;
    private static native String[] credential(String root,String vault,String binding,String account);
    @Override public void onCreate(Bundle state){
        super.onCreate(state);setResult(RESULT_CANCELED);getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        r=FillService.take(getIntent().getAction());if(r==null || state!=null){finish();return;}
        LinearLayout col=new LinearLayout(this);col.setOrientation(LinearLayout.VERTICAL);int pad=(int)(20*getResources().getDisplayMetrics().density);col.setPadding(pad,pad,pad,pad);
        TextView title=new TextView(this);title.setText("Upass · 填充到 " + r.pkg);title.setTextSize(20);col.addView(title);
        TextView scope=new TextView(this);scope.setText("请核对应用身份。在对应登录条目中添加名为 Android App 的自定义字段，值为下方包名与签名。首次绑定前请确认该应用来自可信发行方。");col.addView(scope);
        TextView binding=new TextView(this);binding.setText(r.binding);binding.setTextIsSelectable(true);col.addView(binding);
        EditText vault=new EditText(this);vault.setHint("库名（留空：私人保管库）");vault.setSingleLine();vault.setSaveEnabled(false);col.addView(vault);
        EditText account=new EditText(this);account.setHint("账号（仅一个匹配时可留空）");account.setSingleLine();account.setSaveEnabled(false);col.addView(account);
        Button ok=new Button(this);ok.setText("生物验证并填充");col.addView(ok);Button cancel=new Button(this);cancel.setText("取消");cancel.setOnClickListener(v->finish());col.addView(cancel);
        TextView status=new TextView(this);col.addView(status);
        col.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);ScrollView sc=new ScrollView(this);sc.addView(col);setContentView(sc);
        ok.setOnClickListener(v->{if(!r.live()){finish();return;}ok.setEnabled(false);
            String name=vault.getText().toString(), user=account.getText().toString();String root=new File(getFilesDir(),"nsh/app.upass.desktop").getPath();
            new Thread(()->{String[] pair=credential(root,name,r.binding,user);runOnUiThread(()->{
                if(stopped || isFinishing() || !r.live()){finish();return;}
                try {if(!FillService.binding(this,r.pkg).equals(r.binding)){finish();return;}}catch(Exception e){finish();return;}
                if(pair==null || pair.length!=2){status.setText("未填充。请核对条目绑定、账号、本库生物验证，并先锁定已打开的库。");ok.setEnabled(true);return;}
                Dataset.Builder dataset=new Dataset.Builder(FillService.label(this,"Upass"));if(r.user!=null)dataset.setValue(r.user,AutofillValue.forText(pair[0]));dataset.setValue(r.pass,AutofillValue.forText(pair[1]));
                setResult(RESULT_OK,new Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT,dataset.build()));finish();
            });}).start();
        });
    }
    @Override public void onStop(){super.onStop();stopped=true;finish();}
}
