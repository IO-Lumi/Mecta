package io.lumi.mecta;

import android.app.*;
import android.content.*;
import android.net.*;
import android.os.*;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.lang.ref.WeakReference;
import java.net.ConnectException;
import java.net.HttpURLConnection;
import java.net.MalformedURLException;
import java.net.SocketTimeoutException;
import java.net.URL;
import java.net.URLConnection;
import java.net.UnknownHostException;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CodingErrorAction;
import java.security.SecureRandom;
import java.util.Locale;
import java.util.concurrent.*;
import java.util.zip.GZIPInputStream;
import java.util.zip.InflaterInputStream;
import java.util.zip.ZipException;
import javax.net.ssl.SSLException;
import org.json.JSONObject;
import static java.nio.charset.StandardCharsets.UTF_8;

public final class MainActivity extends Activity implements SurfaceHolder.Callback {
    static { System.loadLibrary("mecta_android"); }
    private static native int attach(Surface surface, byte[] directory);
    private static native void detach();
    private static native void message(int event, byte[] text);
    private static native void touch(int kind, float x, float y);
    private static native int draw(int w, int h, float scale, double time);
    private static native byte[] action();
    static native byte[] errorText();
    private static native int capture();

    private static volatile WeakReference<MainActivity> current = new WeakReference<>(null);
    private final HandlerThread renderer = new HandlerThread("Mecta Vulkan");
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    private final Latency latency = new Latency(this);
    private Sheet importer;
    SurfaceView surfaceView;
    private Handler render;
    private Choreographer clock;
    private int width, height;
    private float scale, startX, startY, lastY;
    private int pointerId = -1;
    private boolean attached, visible, requested, dragging;
    private String pending;
    private String pendingLink;
    private volatile boolean scene;
    private static final int MAX_SUBSCRIPTION_BYTES = 8 * 1024 * 1024;
    private static final int MAX_REDIRECTS = 5;

    private static final class FetchError extends IOException {
        FetchError(String message) { super(message); }
    }

    static void status(int state) {
        status(state, "");
    }

    static void status(int state, String detail) {
        MainActivity a = current.get();
        if (a != null) a.send(state, detail == null ? "" : detail);
    }

    void send(int code, String value) {
        render.post(() -> {
            message(code, value.getBytes(UTF_8));
            request();
        });
    }

    private void request() {
        if (attached && visible && !requested) {
            requested = true;
            clock.postFrameCallback(this::frame);
        }
    }

    private final Runnable wake = this::request;
    private void frame(long nanos) {
        requested = false;
        if (!attached || !visible) return;
        int delay = draw(width, height, scale, nanos / 1e9);
        if (delay == -2) { attached = false; error(); return; }
        scene=capture()!=0;
        byte[] command = action();
        if (command != null) runOnUiThread(() -> handle(command));
        render.removeCallbacks(wake);
        if (delay == 0) request();
        else if (delay > 0) render.postDelayed(wake, delay);
    }

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        renderer.start();
        render = new Handler(renderer.getLooper());
        render.post(() -> clock = Choreographer.getInstance());
        current = new WeakReference<>(this);
        receiveLink(getIntent());
        SurfaceView view = new SurfaceView(this);
        surfaceView = view;
        // SwiftShader on the preview AVD is fill-rate limited. Keep touch and
        // layout in device dp, only scaling the backing buffer.
        if (getPackageName().endsWith(".preview")) {
            view.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->{
                if (r>l && b>t && (r-l!=or-ol || b-t!=ob-ot)) {
                    float factor=Math.min(1f, 520f/Math.min(r-l,b-t));
                    view.getHolder().setFixedSize(Math.round((r-l)*factor), Math.round((b-t)*factor));
                }
            });
        }
        view.getHolder().addCallback(this);
        FrameLayout root = new FrameLayout(this);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                    insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });
        root.addView(view);
        setContentView(root);
        view.setOnTouchListener((v, event) -> {
            int k = event.getActionMasked();
            float density = getResources().getDisplayMetrics().density;
            if (k == MotionEvent.ACTION_DOWN) {
                pointerId = event.getPointerId(0);
                float x = event.getX(0), y = event.getY(0);
                dragging = false;
                startX = x;
                startY = lastY = y;
                float tx = x / density, ty = y / density;
                render.post(() -> { touch(0, tx, ty); request(); });
                return true;
            }
            if (pointerId < 0) return true;
            if (k == MotionEvent.ACTION_MOVE) {
                int index = event.findPointerIndex(pointerId);
                if (index < 0) return true;
                float x = event.getX(index), y = event.getY(index);
                float dx = x - startX, dy = y - startY;
                float slop = ViewConfiguration.get(this).getScaledTouchSlop();
                boolean startScroll = !scene && !dragging
                    && Math.abs(dy) > slop * 1.15f
                    && Math.abs(dy) > Math.abs(dx) * 1.25f;
                float delta = y - lastY;
                lastY = y;
                boolean scroll = dragging || startScroll;
                if (startScroll) dragging = true;
                float tx = x / density, ty = y / density;
                float scrollDelta = delta / density;
                render.post(() -> {
                    if (startScroll) touch(3, 0, 0);
                    if (scroll) {
                        touch(2, tx, ty);
                        if (delta != 0f) touch(4, scrollDelta, 0);
                    } else {
                        touch(2, tx, ty);
                    }
                    request();
                });
                return true;
            }
            if (k == MotionEvent.ACTION_UP || k == MotionEvent.ACTION_POINTER_UP) {
                int actionIndex = event.getActionIndex();
                if (event.getPointerId(actionIndex) != pointerId) return true;
                float x = event.getX(actionIndex), y = event.getY(actionIndex);
                boolean wasScroll = dragging;
                pointerId = -1;
                dragging = false;
                float tx = x / density, ty = y / density;
                render.post(() -> {
                    if (wasScroll) {
                        touch(2, tx, ty);
                        touch(5, 0, 0);
                    } else {
                        touch(1, tx, ty);
                    }
                    request();
                });
                return true;
            }
            if (k == MotionEvent.ACTION_CANCEL) {
                pointerId = -1;
                dragging = false;
                render.post(() -> {
                    touch(3, 0, 0);
                    touch(5, 0, 0);
                    request();
                });
                return true;
            }
            return true;
        });
    }

    @Override public void surfaceCreated(SurfaceHolder holder) {}
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int w, int h) {
        Surface surface = holder.getSurface();
        float density = getResources().getDisplayMetrics().density * w / Math.max(1,surfaceView.getWidth());
        render.post(() -> {
            width=w; height=h; scale=density;
            if (!attached) {
                attached = attach(surface, getFilesDir().getAbsolutePath().getBytes(UTF_8)) == 1;
                if (!attached) { error(); return; }
                message(Tunnel.state, new byte[0]);
                theme();
                runOnUiThread(this::deliverLink);
            }
            request();
        });
    }

    @Override public void surfaceDestroyed(SurfaceHolder holder) {
        CountDownLatch released = new CountDownLatch(1);
        render.post(() -> {
            attached = false;
            render.removeCallbacks(wake);
            detach();
            released.countDown();
        });
        try { released.await(); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }

    private void theme() {
        int mode=getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK;
        send(10,mode==android.content.res.Configuration.UI_MODE_NIGHT_YES?"dark":"light");
    }
    @Override public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        theme();
    }
    @Override protected void onResume() {
        super.onResume();
        render.post(() -> { visible=true; request(); });
    }
    @Override protected void onPause() {
        render.post(() -> visible=false);
        super.onPause();
    }
    @Override protected void onDestroy() {
        if (current.get()==this) current.clear();
        latency.shutdown();
        if (importer != null) importer.dismiss();
        io.shutdownNow();
        renderer.quitSafely();
        super.onDestroy();
    }
    private void error() {
        byte[] raw = errorText();
        String detail = raw == null ? "" : new String(raw, UTF_8);
        String text = "Не удалось создать графическую поверхность (OpenGL ES / Vulkan).";
        if (!detail.isEmpty()) text += "\n\n" + detail;
        final String message = text;
        runOnUiThread(() -> new AlertDialog.Builder(this).setTitle("Mecta")
            .setMessage(message)
            .setPositiveButton("Закрыть",(d,i)->finish()).show());
    }

    private void handle(byte[] raw) {
        if (isFinishing() || isDestroyed()) return;
        try {
            JSONObject data = new JSONObject(new String(raw, UTF_8));
            switch (data.getString("cmd")) {
                case "subscription":
                case "import":
                    showImport(data);
                    break;
                case "importResult":
                    if (importer != null) importer.result(data.optString("error"));
                    else if (data.optBoolean("link")) showImport(data);
                    break;
                case "ping": latency.measure(data); break;
                case "cancelPing": latency.cancel(); break;
                case "share":
                    startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain")
                        .putExtra(Intent.EXTRA_TEXT,data.getString("text")),"Mecta"));
                    break;
                case "photo":
                    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("image/*")
                        .addCategory(Intent.CATEGORY_OPENABLE),data.getBoolean("power")?32:31);
                    break;
                case "edit":
                case "delete":
                case "reset":
                    new Sheet(this, data).showSettings(data);
                    break;
                case "refresh": fetch(data,false); break;
                case "check": fetch(data,true); break;
                case "download":
                    startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(data.getString("url")))); break;
                case "licenses":
                    io.execute(() -> {
                        try (InputStream file = getAssets().open("licenses.txt")) {
                            String text=read(file);
                            runOnUiThread(() -> {
                                TextView body=new TextView(this);
                                body.setText(text); body.setPadding(32,16,32,16);
                                ScrollView scroll=new ScrollView(this); scroll.addView(body);
                                new AlertDialog.Builder(this).setTitle("Лицензии").setView(scroll)
                                    .setPositiveButton("Закрыть",null).show();
                            });
                        } catch(Exception e) { send(5,""); }
                    });
                    break;
                case "start":
                    pending = data.toString();
                    if(!data.getBoolean("tun")){startTunnel();break;}
                    Intent permission = VpnService.prepare(this);
                    if (permission==null) startTunnel();
                    else startActivityForResult(permission, 17);
                    break;
                case "stop":
                    pending=null;
                    new Thread(Tunnel::disconnect,"Mecta disconnect").start();
                    break;
            }
        } catch(Exception e) { send(pending==null?19:3,""); pending=null; }
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        receiveLink(intent);
        deliverLink();
    }

    private void receiveLink(Intent intent) {
        if(intent!=null && Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData()!=null) {
            String scheme=intent.getData().getScheme();
            if("incy".equalsIgnoreCase(scheme)||"mecta".equalsIgnoreCase(scheme))
                pendingLink=intent.getData().toString();
        }
    }

    private void deliverLink() {
        if(pendingLink==null)return;
        String link=pendingLink;
        pendingLink=null;
        send(21,link);
    }

    private void showImport(JSONObject data) {
        if (importer == null) {
            importer = new Sheet(this,data);
            importer.setOnDismissListener(d -> { if (d == importer) importer = null; });
            importer.showImport();
        }
        if (data.has("url")) importer.provider(data.optString("url"), data.optString("name"));
        else if (data.has("error")) importer.result(data.optString("error"));
    }

    private static byte[] readBytes(InputStream stream) throws IOException {
        ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        byte[] buf=new byte[16384];
        for (int n;(n=stream.read(buf))!=-1;) {
            if (bytes.size()+n>MAX_SUBSCRIPTION_BYTES) {
                throw new FetchError("Ответ подписки слишком большой. Максимальный размер — 8 МБ.");
            }
            bytes.write(buf,0,n);
        }
        return bytes.toByteArray();
    }

    private static String read(InputStream stream) throws IOException {
        return new String(readBytes(stream), UTF_8);
    }

    private static String decodeUtf8(byte[] bytes) throws FetchError {
        CharsetDecoder decoder=UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT);
        try {
            return decoder.decode(ByteBuffer.wrap(bytes)).toString();
        } catch(CharacterCodingException e) {
            throw new FetchError("Ответ сервера не в кодировке UTF-8.");
        }
    }

    private static String bodyHead(String body) {
        String text=body;
        if (text.startsWith("\uFEFF")) text=text.substring(1);
        text=text.trim();
        if (text.length()>64) text=text.substring(0,64);
        return text.toLowerCase(Locale.ROOT);
    }

    private static boolean flagged(String value) {
        if (value==null) return false;
        String v=value.trim().toLowerCase(Locale.ROOT);
        return !v.isEmpty() && !v.equals("0") && !v.equals("false");
    }

    private static String httpMessage(int status) {
        switch(status) {
            case 400: return "Сервер отклонил запрос (HTTP 400). Проверьте ссылку.";
            case 401:
            case 403: return "Доступ запрещён (HTTP "+status+"). Проверьте ссылку или войдите в аккаунт провайдера.";
            case 404: return "Подписка не найдена (HTTP 404). Проверьте ссылку.";
            case 429: return "Слишком много запросов (HTTP 429). Попробуйте позже.";
            default:
                if (status>=500) return "Сервер подписки временно недоступен (HTTP "+status+").";
                return "Сервер вернул ошибку HTTP "+status+".";
        }
    }

    private static boolean validHwid(String id) {
        if (id.length()!=32) return false;
        for (int i=0;i<id.length();i++) {
            char c=id.charAt(i);
            boolean hex=(c>='0'&&c<='9')||(c>='a'&&c<='f')||(c>='A'&&c<='F');
            if (!hex) return false;
        }
        return true;
    }

    private String loadHwid() throws FetchError {
        File file=new File(getFilesDir(),"hwid");
        String corrupt="Повреждён файл HWID; сохраните его копию и удалите для создания нового ID.";
        if (file.exists()) {
            if (file.length()>1024) throw new FetchError(corrupt);
            try (InputStream input=new FileInputStream(file)) {
                ByteArrayOutputStream raw=new ByteArrayOutputStream();
                byte[] buf=new byte[256];
                for (int n;(n=input.read(buf))!=-1;) {
                    if (raw.size()+n>1024) throw new FetchError(corrupt);
                    raw.write(buf,0,n);
                }
                String id=new String(raw.toByteArray(),UTF_8).trim();
                if (validHwid(id)) return id.toLowerCase(Locale.ROOT);
            } catch(FetchError e) {
                throw e;
            } catch(IOException e) {
                throw new FetchError("Не удалось прочитать файл HWID.");
            }
            throw new FetchError(corrupt);
        }
        byte[] bytes=new byte[16];
        new SecureRandom().nextBytes(bytes);
        StringBuilder out=new StringBuilder(32);
        for (byte b:bytes) {
            out.append(Character.forDigit((b>>>4)&0xf,16));
            out.append(Character.forDigit(b&0xf,16));
        }
        String id=out.toString();
        try (FileOutputStream stream=openFileOutput("hwid",Context.MODE_PRIVATE)) {
            stream.write(id.getBytes(UTF_8));
            stream.getFD().sync();
        } catch(IOException e) {
            throw new FetchError("Не удалось создать HWID.");
        }
        return id;
    }

    private String download(String rawUrl, boolean feed) throws FetchError {
        String source=rawUrl==null?"":rawUrl.trim();
        if (source.isEmpty()) throw new FetchError("Пустая ссылка подписки.");
        URL current;
        try {
            current=new URL(source);
        } catch(MalformedURLException e) {
            throw new FetchError("Некорректная ссылка подписки. Используйте ссылку http:// или https://.");
        }
        String hwid=null;
        for (int redirects=0;;redirects++) {
            String protocol=current.getProtocol()==null?"":current.getProtocol().toLowerCase(Locale.ROOT);
            boolean https=protocol.equals("https");
            if (!https&&!protocol.equals("http")) {
                throw new FetchError("Поддерживаются только ссылки http:// и https://.");
            }
            if (current.getHost()==null||current.getHost().isEmpty()) {
                throw new FetchError("Некорректная ссылка подписки. Укажите адрес сервера.");
            }
            HttpURLConnection c=null;
            try {
                URLConnection raw=current.openConnection();
                if (!(raw instanceof HttpURLConnection)) {
                    throw new FetchError("Поддерживаются только ссылки http:// и https://.");
                }
                c=(HttpURLConnection)raw;
                c.setInstanceFollowRedirects(false);
                c.setConnectTimeout(12000);
                c.setReadTimeout(18000);
                c.setUseCaches(false);
                c.setRequestProperty("User-Agent","Mecta/1.0");
                c.setRequestProperty("Accept","*/*");
                c.setRequestProperty("Accept-Encoding","identity");
                if (https) {
                    if (hwid==null) hwid=loadHwid();
                    c.setRequestProperty("x-device-os","Android");
                    String release=Build.VERSION.RELEASE;
                    c.setRequestProperty("x-ver-os",release==null||release.isEmpty()?"unknown":release);
                    String model=Build.MODEL;
                    c.setRequestProperty("x-device-model",model==null||model.isEmpty()?"Android":model);
                    c.setRequestProperty("x-hwid",hwid);
                }
                int status=c.getResponseCode();
                if (flagged(c.getHeaderField("x-hwid-max-devices-reached"))) {
                    throw new FetchError("Достигнут лимит устройств. Проверьте список устройств у провайдера.");
                }
                if (flagged(c.getHeaderField("x-hwid-not-supported"))) {
                    throw new FetchError("Провайдер не принял HWID. Уточните у него поддерживаемый формат.");
                }
                if (status==301||status==302||status==303||status==307||status==308) {
                    if (redirects>=MAX_REDIRECTS) {
                        throw new FetchError("Слишком много перенаправлений при загрузке подписки.");
                    }
                    String location=c.getHeaderField("Location");
                    if (location==null||location.trim().isEmpty()) {
                        throw new FetchError("Сервер вернул пустое перенаправление.");
                    }
                    URL next;
                    try {
                        next=new URL(current,location.trim());
                    } catch(MalformedURLException e) {
                        throw new FetchError("Сервер вернул некорректный адрес перенаправления.");
                    }
                    String nextProtocol=next.getProtocol()==null?"":next.getProtocol().toLowerCase(Locale.ROOT);
                    if (!nextProtocol.equals("http")&&!nextProtocol.equals("https")) {
                        throw new FetchError("Сервер перенаправил на неподдерживаемый адрес.");
                    }
                    current=next;
                    continue;
                }
                if (status!=200) throw new FetchError(httpMessage(status));
                InputStream input=c.getInputStream();
                String encoding=c.getContentEncoding();
                if (encoding!=null) {
                    String lowerEncoding=encoding.toLowerCase(Locale.ROOT);
                    if (lowerEncoding.contains("gzip")) input=new GZIPInputStream(input);
                    else if (lowerEncoding.contains("deflate")) input=new InflaterInputStream(input);
                }
                String body;
                try (InputStream stream=input) {
                    body=decodeUtf8(readBytes(stream));
                }
                String head=bodyHead(body);
                if (head.startsWith("<!doctype html")||head.startsWith("<html")||head.startsWith("<?xml")) {
                    throw new FetchError(feed
                        ?"Сервер вернул HTML-страницу вместо данных об обновлениях."
                        :"Сервер вернул HTML-страницу вместо подписки. Проверьте ссылку и при необходимости войдите в аккаунт провайдера.");
                }
                return body;
            } catch(FetchError e) {
                throw e;
            } catch(SocketTimeoutException e) {
                throw new FetchError("Превышено время ожидания ответа сервера.");
            } catch(UnknownHostException e) {
                throw new FetchError("Не удалось найти сервер. Проверьте интернет и адрес ссылки.");
            } catch(SSLException e) {
                throw new FetchError("Ошибка защищённого соединения (TLS). Проверьте дату и время на устройстве.");
            } catch(ConnectException e) {
                throw new FetchError("Не удалось подключиться к серверу подписки.");
            } catch(ZipException e) {
                throw new FetchError("Не удалось распаковать ответ сервера.");
            } catch(IOException e) {
                throw new FetchError("Ошибка сети при загрузке подписки. Проверьте подключение к интернету.");
            } finally {
                if (c!=null) c.disconnect();
            }
        }
    }

    void fetch(JSONObject data, boolean feed) {
        send(8,"");
        io.execute(()->{
            try {
                String body=download(data.getString("url"),feed);
                if (feed) send(6,body);
                else send(4,data.put("body",body).toString());
            } catch(FetchError e) {
                send(20,e.getMessage());
            } catch(Exception e) {
                send(20,"Не удалось загрузить данные. Проверьте подключение к интернету.");
            }
        });
    }

    @Override protected void onActivityResult(int request, int result, Intent data){
        super.onActivityResult(request,result,data);
        if ((request==31 || request==32) && result==RESULT_OK && data!=null && data.getData()!=null) {
            Uri uri=data.getData();
            io.execute(()->{
                try {
                    android.graphics.ImageDecoder.Source src=android.graphics.ImageDecoder.createSource(getContentResolver(),uri);
                    android.graphics.Bitmap image=android.graphics.ImageDecoder.decodeBitmap(src,(decoder,info,source)->{
                        int w=info.getSize().getWidth(), h=info.getSize().getHeight();
                        double ratio=Math.min(1.,(request==31?1920.:640.)/Math.max(w,h));
                        decoder.setTargetSize(Math.max(1,(int)(ratio*w)),Math.max(1,(int)(ratio*h)));
                        decoder.setAllocator(android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE);
                    });
                    File temp=new File(getFilesDir(),"import.tmp");
                    try(FileOutputStream file=new FileOutputStream(temp)){
                        if(!image.compress(android.graphics.Bitmap.CompressFormat.PNG,100,file))throw new IOException();
                        file.getFD().sync();
                    }
                    if(!temp.renameTo(new File(getFilesDir(),request==31?"wall.png":"power.png")))throw new IOException();
                    send(request==31?11:12,"");
                } catch(Exception e){send(5,"");}
            });
        }
        if(request==17){
            if(result==RESULT_OK && pending!=null) startTunnel();
            else {pending=null; send(0,"");}
        }
    }

    private void startTunnel(){
        try{
            startForegroundService(new Intent(this,Tunnel.class).putExtra("config",pending));
        } catch(Exception e){send(3,"");}
        pending=null;
    }
}
