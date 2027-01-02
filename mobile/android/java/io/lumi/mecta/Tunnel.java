package io.lumi.mecta;

import android.app.*;
import org.json.*;
import android.content.pm.ServiceInfo;
import android.content.Intent;
import android.net.VpnService;
import android.os.ParcelFileDescriptor;
import java.io.IOException;
import java.util.concurrent.*;
import static java.nio.charset.StandardCharsets.UTF_8;

public final class Tunnel extends VpnService {
    static { System.loadLibrary("mecta_android"); }
    private static native int core(int fd,byte[] library,byte[] config);
    private static final ScheduledExecutorService worker=Executors.newSingleThreadScheduledExecutor();
    static volatile int state;
    private volatile boolean closing;
    private boolean started;
    static volatile Tunnel live;
    private ParcelFileDescriptor vpn;
    private ScheduledFuture<?> watchdog;
    private static final String CHANNEL="mecta_vpn";

    private void update(int next) {
        update(next,"");
    }

    private void update(int next,String detail) {
        state=next;
        MainActivity.status(next,detail);
    }

    private String coreError() {
        try {
            byte[] raw=MainActivity.errorText();
            return raw==null?null:new String(raw,UTF_8);
        } catch(Throwable ignored) {
            return null;
        }
    }

    private Notification notification(String status) {
        PendingIntent open=PendingIntent.getActivity(this,0,new Intent(this,MainActivity.class)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),PendingIntent.FLAG_IMMUTABLE);
        PendingIntent stop=PendingIntent.getService(this,1,new Intent(this,Tunnel.class)
            .setAction("disconnect"),PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this,CHANNEL).setSmallIcon(android.R.drawable.ic_lock_lock)
            .setContentTitle("Mecta").setContentText(status).setContentIntent(open)
            .setOnlyAlertOnce(true).setOngoing(true)
            .addAction(new Notification.Action.Builder(null,"Отключить",stop).build()).build();
    }

    @Override public int onStartCommand(Intent intent,int flags,int id) {
        if(intent==null || "disconnect".equals(intent.getAction())) {
            stopSelf(); return START_NOT_STICKY;
        }
        if(started) return START_NOT_STICKY;
        started=true;
        live=this;
        closing=false;
        update(1);
        try {
            NotificationManager nm=getSystemService(NotificationManager.class);
            nm.createNotificationChannel(new NotificationChannel(CHANNEL,"Mecta VPN",NotificationManager.IMPORTANCE_LOW));
            JSONObject data=new JSONObject(intent.getStringExtra("config"));
            boolean tun=data.getBoolean("tun");
            if(tun && VpnService.prepare(this)!=null) throw new IllegalStateException();
            Notification status=notification(tun?"Запуск VPN…":"Запуск прокси…");
            if(android.os.Build.VERSION.SDK_INT>=34)
                startForeground(23,status,tun?ServiceInfo.FOREGROUND_SERVICE_TYPE_SYSTEM_EXEMPTED:ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
            else startForeground(23,status);
            worker.execute(()->connect(data,tun));
        }catch(Exception e){update(3,e.toString());stopSelf();}
        return START_NOT_STICKY;
    }

    static void resolveEndpoint(JSONObject configObject) throws Exception {
        JSONArray outbounds=configObject.getJSONArray("outbounds");
        JSONObject proxy=outbounds.getJSONObject(0);
        JSONObject settings=proxy.getJSONObject("settings");
        // Current Xray uses flat outbound settings. Older configs used arrays.
        JSONArray endpoints=settings.has("address") ? new JSONArray().put(settings) : settings.optJSONArray("vnext");
        if(endpoints==null)endpoints=settings.optJSONArray("servers");
        if(endpoints!=null)for(int i=0;i<endpoints.length();i++){
            JSONObject endpoint=endpoints.getJSONObject(i);
            String host=endpoint.getString("address");
            String ip=java.net.InetAddress.getByName(host).getHostAddress();
            endpoint.put("address",ip);
            JSONObject stream=proxy.optJSONObject("streamSettings");
            if(stream!=null)for(String key:new String[]{"tlsSettings","realitySettings"}){
                JSONObject security=stream.optJSONObject(key);
                if(security!=null && security.optString("serverName").isEmpty())security.put("serverName",host);
            }
        }
    }

    private void connect(JSONObject data, boolean tun) {
        try {
            if(closing) return;
            // Resolve the uplink using Android's resolver before opening TUN.
            // A standalone Go executable cannot use Android's Java DNS API.
            JSONObject configObject=data.getJSONObject("config");
            resolveEndpoint(configObject);
            if(closing)return;
            if(tun) {
                Builder b=new Builder().setSession("Mecta").setMtu(1500)
                    .addAddress("172.19.0.1",30).addAddress("fdfe:dcba:9876::1",126)
                    .addRoute("0.0.0.0",0).addRoute("::",0).addDnsServer(data.getString("dns"));
                JSONObject split=data.getJSONObject("split");
                JSONArray apps=split.getJSONArray("apps");
                boolean enabled=split.getBoolean("enabled");
                boolean only=enabled && "only".equals(split.getString("mode"));
                if(only && apps.length()==0) throw new IOException();
                if(!only)b.addDisallowedApplication(getPackageName());
                if(enabled)for(int i=0;i<apps.length();i++){
                    String pkg=apps.getJSONObject(i).getString("target");
                    if(pkg.equals(getPackageName())) throw new IOException();
                    if(only)b.addAllowedApplication(pkg);else b.addDisallowedApplication(pkg);
                }
                vpn=b.establish();
                if(vpn==null)throw new IOException();
            }
            byte[] path=(getApplicationInfo().nativeLibraryDir+"/libxray.so").getBytes(UTF_8);
            byte[] config=configObject.toString().getBytes(UTF_8);
            synchronized(this) {
                if(closing){if(vpn!=null)vpn.close();return;}
                if(core(tun?vpn.getFd():-3,path,config)==0)throw new IOException();
            }
            watchdog=worker.scheduleWithFixedDelay(()->{
                if(closing) return;
                if(core(-2,null,null)==0){
                    update(3,coreError());stopSelf();
                }else if(state==1){
                    update(2);
                    getSystemService(NotificationManager.class).notify(23,notification(tun?"VPN активен":"Прокси активен"));
                }
            },400,1500,TimeUnit.MILLISECONDS);
        }catch(Exception e){update(3,e instanceof java.net.UnknownHostException
            ?"Не удалось найти сервер. Проверьте интернет и адрес в профиле."
            :"Не удалось запустить VPN. Проверьте разрешение и правила приложений.");stopSelf();}
    }

    static void disconnect() {
        Tunnel service=live;
        if(service==null){MainActivity.status(0);return;}
        service.closeTunnel();
        service.stopSelf();
    }
    private synchronized void closeTunnel(){
        if(closing)return;
        closing=true;
        if(watchdog!=null)watchdog.cancel(false);
        core(-1,null,null);
        if(vpn!=null)try{vpn.close();}catch(IOException ignored){}
        vpn=null;
        if(live==this)live=null;
        if(state!=3)update(0);
    }
    @Override public void onRevoke(){ disconnect(); }
    @Override public void onDestroy(){
        closeTunnel();
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
}
