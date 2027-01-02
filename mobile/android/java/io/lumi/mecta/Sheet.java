package io.lumi.mecta;

import android.app.Dialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.graphics.*;
import android.graphics.drawable.*;
import android.os.Build;
import android.text.*;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import java.net.URL;
import java.util.Locale;
import org.json.JSONObject;
import static android.view.ViewGroup.LayoutParams.*;

// A single keyboard-aware sheet over the live Mecta surface. Text stays in a
// native editor for selection, IME composition and accessibility.
final class Sheet extends Dialog {
    private final MainActivity owner;
    private final boolean dark, english, reduced;
    private final int ink, secondary, tint, edge, fieldColor;
    private final Typeface regular, semibold;
    private final LinearLayout body;
    private final ScrollView scroll;
    private final FrameLayout root;
    private TextView error, paste, preview, confirm, manual;
    private EditText source, name;
    private String raw = "", url = "", suggested = "";
    private boolean working;
    private final java.util.ArrayList<View> lenses = new java.util.ArrayList<>();
    private String previousGeometry = "";
    private final int[] origin = new int[2], position = new int[2];

    private String tr(String ru,String en) { return english ? en : ru; }
    private int dp(int value) { return Math.round(value * owner.getResources().getDisplayMetrics().density); }
    private int alpha(int color,int a) { return (color & 0xffffff) | (a << 24); }

    Sheet(MainActivity activity,JSONObject style) {
        super(activity,android.R.style.Theme_Translucent_NoTitleBar);
        owner = activity;
        english = style.optBoolean("english");
        dark = style.optBoolean("dark",true);
        reduced = style.optBoolean("reduced");
        ink = dark ? 0xfff8faff : 0xff101523;
        secondary = dark ? 0xffb7c1d6 : 0xff556079;
        edge = alpha(ink, dark ? 44 : 29);
        tint = 0xff000000 | style.optInt("accent",0x0a84ff);
        fieldColor = alpha(ink, dark ? 19 : 14);
        regular = Typeface.createFromAsset(owner.getAssets(),"Inter-Regular.ttf");
        semibold = Typeface.createFromAsset(owner.getAssets(),"Inter-SemiBold.ttf");

        Window window = getWindow();
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        window.setDimAmount(0f);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
            | WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        window.setWindowAnimations(0);
        root = new FrameLayout(owner);
        root.setFocusableInTouchMode(true);
        root.setOnClickListener(v -> dismiss());
        root.setOnApplyWindowInsetsListener((v,insets) -> {
            int bottom = insets.getSystemWindowInsetBottom();
            if (Build.VERSION.SDK_INT >= 30) {
                bottom = Math.max(bottom,insets.getInsets(WindowInsets.Type.ime()).bottom);
            }
            v.setPadding(insets.getSystemWindowInsetLeft()+dp(10),insets.getSystemWindowInsetTop()+dp(8),
                         insets.getSystemWindowInsetRight()+dp(10),bottom+dp(10));
            return insets;
        });
        scroll = new ScrollView(owner);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setOverScrollMode(View.OVER_SCROLL_IF_CONTENT_SCROLLS);
        scroll.setClickable(true);
        scroll.setBackground(shape(dark ? 0x30090e20 : 0x33ffffff,30,0));
        scroll.setClipToOutline(true);
        lenses.add(scroll);
        root.getViewTreeObserver().addOnPreDrawListener(this::syncGlass);
        body = new LinearLayout(owner);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(dp(20),dp(15),dp(20),dp(20));
        body.setClickable(true);
        scroll.addView(body,new FrameLayout.LayoutParams(MATCH_PARENT,WRAP_CONTENT));
        root.addView(scroll,new FrameLayout.LayoutParams(MATCH_PARENT,WRAP_CONTENT,Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL));
        root.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->{
            int available = r-l-v.getPaddingLeft()-v.getPaddingRight();
            ViewGroup.LayoutParams lp = scroll.getLayoutParams();
            int w = available > dp(520) ? dp(520) : MATCH_PARENT;
            if (lp.width != w) { lp.width=w;scroll.setLayoutParams(lp); }
        });
        setContentView(root);
        window.setLayout(MATCH_PARENT,MATCH_PARENT);
    }

    // Both windows report absolute coordinates, including cutouts and the IME.
    // Send geometry only when a lens moves, resizes, or changes press state.
    private boolean syncGlass() {
        if (!isShowing()) return true;
        owner.surfaceView.getLocationOnScreen(origin);
        StringBuilder next = new StringBuilder("[");
        float factor=(float)owner.surfaceView.getHolder().getSurfaceFrame().width()/Math.max(1,owner.surfaceView.getWidth());
        for (View v : lenses) {
            if (!v.isShown()) continue;
            v.getLocationOnScreen(position);
            if (next.length()>1) next.append(',');
            next.append('[').append((position[0]-origin[0])*factor).append(',').append((position[1]-origin[1])*factor)
                .append(',').append(v.getWidth()*factor).append(',').append(v.getHeight()*factor)
                .append(',').append(v==scroll ? 0 : v.getTag()).append(',').append(v.isPressed()?1:0).append(']');
        }
        String layout = next.append(']').toString();
        if (!layout.equals(previousGeometry)) {
            previousGeometry=layout;
            owner.send(23,layout);
        }
        return true;
    }

    @Override protected void onStop() {
        owner.send(23,"[]");
        super.onStop();
    }

    private GradientDrawable shape(int color,int radius,int border) {
        GradientDrawable background = new GradientDrawable();
        background.setColor(color);
        background.setCornerRadius(dp(radius));
        background.setStroke(Math.max(1,dp(1)),border);
        return background;
    }

    private TextView label(String text,int size,int color,boolean bold) {
        TextView view = new TextView(owner);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setTypeface(bold ? semibold : regular);
        view.setIncludeFontPadding(false);
        view.setGravity(Gravity.CENTER_VERTICAL);
        return view;
    }

    private TextView button(String title,int kind,Runnable click) {
        TextView view=label(title,15,ink,true);
        view.setGravity(Gravity.CENTER);
        view.setPadding(dp(8),dp(4),dp(8),dp(4));
        view.setMinHeight(dp(48));
        view.setTag(kind);
        lenses.add(view);
        view.setOnTouchListener((v,e)->{ v.postInvalidateOnAnimation();return false; });
        view.setOnClickListener(v->click.run());
        view.setAccessibilityDelegate(new View.AccessibilityDelegate(){
            @Override public void onInitializeAccessibilityNodeInfo(View v,android.view.accessibility.AccessibilityNodeInfo node){
                super.onInitializeAccessibilityNodeInfo(v,node);
                node.setClassName(Button.class.getName());
            }
        });
        return view;
    }

    private void add(View v,int top) {
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(MATCH_PARENT,WRAP_CONTENT);
        lp.topMargin=dp(top);
        body.addView(v,lp);
    }

    private void header(String title) {
        LinearLayout bar = new LinearLayout(owner);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.addView(label(title,22,ink,true),new LinearLayout.LayoutParams(0,WRAP_CONTENT,1));
        TextView close=button("×",1,this::dismiss);
        close.setTextSize(23);
        close.setContentDescription(tr("Закрыть","Close"));
        bar.addView(close,new LinearLayout.LayoutParams(dp(44),dp(44)));
        add(bar,0);
    }

    private EditText input(String hint,boolean secret) {
        EditText edit=new EditText(owner);
        edit.setTextSize(15);
        edit.setHint(hint);
        edit.setTextColor(ink);
        edit.setHintTextColor(secondary);
        edit.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        edit.setSaveEnabled(false);
        edit.setSingleLine(!secret);
        edit.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS |
            (secret ? InputType.TYPE_TEXT_FLAG_MULTI_LINE | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD : 0));
        edit.setImeOptions(EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_DONE);
        edit.setTypeface(regular);
        edit.setMaxLines(secret ? 4 : 1);
        edit.setMinHeight(dp(secret ? 78 : 54));
        edit.setGravity((secret ? Gravity.TOP : Gravity.CENTER_VERTICAL) | Gravity.START);
        edit.setPadding(dp(16),dp(14),dp(16),dp(14));
        edit.setBackground(shape(fieldColor,17,edge));
        edit.setOnFocusChangeListener((v,focus)->v.setBackground(shape(fieldColor,17,focus ? tint : edge)));
        return edit;
    }

    private void open() {
        show();
        root.requestFocus();
        if (!reduced) {
            scroll.setAlpha(0f);
            scroll.animate().alpha(1).setDuration(260)
                .setInterpolator(new android.view.animation.PathInterpolator(.18f,.87f,.23f,1f)).start();
        }
    }

    private void keyboard(EditText field) {
        field.requestFocus();
        field.setSelection(field.length());
        field.post(()->owner.getSystemService(InputMethodManager.class).showSoftInput(field,InputMethodManager.SHOW_IMPLICIT));
    }

    private void hideKeyboard() {
        owner.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(root.getWindowToken(),0);
        root.requestFocus();
    }

    void showSettings(JSONObject data) {
        String cmd=data.optString("cmd");
        boolean delete=cmd.equals("delete"), edit=cmd.equals("edit");
        header(edit ? data.optString("title") : delete ? (data.optInt("code")==26 ? tr("Удалить профиль?","Delete profile?") : tr("Удалить подписку?","Delete subscription?")) : tr("Сбросить оформление?","Reset appearance?"));
        int code=data.optInt("code");
        if (edit) {
            name=input(data.optString("title"),false);
            if(code==15)name.setInputType(InputType.TYPE_CLASS_NUMBER);
            name.setText(data.optString("value"));
            add(name,18);
        } else {
            add(label(delete ? (data.optInt("code")==26 ? tr("Все подписки и настройки этого профиля будут удалены.","All subscriptions and settings of this profile will be removed.") : tr("Все серверы этой подписки будут удалены.","All servers in this subscription will be removed."))
                : tr("Профили и настройки подключения сохранятся.","Profiles and connection settings will be kept."),15,secondary,false),16);
        }
        TextView submit=button(edit ? tr("Сохранить","Save") : delete ? tr("Удалить","Delete") : tr("Сбросить","Reset"),delete ? 3 : 2,()->{
            owner.send(edit ? code : delete ? data.optInt("code",9) : 18, edit ? name.getText().toString().trim() : data.optString("index"));
            dismiss();
        });
        add(submit,20);
        open();
        if(edit){
            name.setOnEditorActionListener((v,id,event)->submit.performClick());
            keyboard(name);
            name.selectAll();
        }
    }

    void showImport() {
        header(tr("Добавить подписку","Add subscription"));
        add(label(tr("Ссылка подписки, сервер или JSON","Subscription link, server or JSON"),14,secondary,false),5);
        preview=label("",15,ink,true);
        preview.setPadding(dp(16),dp(15),dp(16),dp(15));
        preview.setBackground(shape(fieldColor,17,edge));
        preview.setTextDirection(View.TEXT_DIRECTION_LTR);
        preview.setVisibility(View.GONE);
        add(preview,18);
        source=input(tr("Вставьте ссылку или конфигурацию","Paste a link or configuration"),true);
        source.setVisibility(View.GONE);
        add(source,18);
        paste=button(tr("Вставить из буфера","Paste from clipboard"),2,this::paste);
        paste.setMinHeight(dp(54));
        add(paste,20);
        manual=button(tr("Ввести вручную","Enter manually"),1,this::editSource);
        add(manual,10);
        name=input(tr("Название (необязательно)","Name (optional)"),false);
        name.setFilters(new InputFilter[]{new InputFilter.LengthFilter(128)});
        add(name,10);
        error=label("",14,dark ? 0xffffb3ae : 0xffaa1426,false);
        error.setVisibility(View.GONE);
        error.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        add(error,12);
        confirm=button("",2,this::submit);
        confirm.setVisibility(View.GONE);
        confirm.setMinHeight(dp(54));
        add(confirm,16);
        name.setOnEditorActionListener((v,id,event)->{hideKeyboard();return true;});
        source.setOnEditorActionListener((v,id,event)->{
            if (id!=EditorInfo.IME_ACTION_DONE) return false;
            submit(); return true;
        });
        open();
    }

    private void paste() {
        try {
            ClipData clip=owner.getSystemService(ClipboardManager.class).getPrimaryClip();
            CharSequence text=clip!=null && clip.getItemCount()>0 ? clip.getItemAt(0).getText() : null;
            if (text==null || text.toString().trim().isEmpty()) {
                problem(tr("В буфере обмена нет текста","No text on the clipboard"));
                return;
            }
            prepare(text.toString());
        } catch (Exception e) {
            problem(tr("Буфер недоступен. Введите ссылку вручную.","Cannot read the clipboard. Enter the link manually."));
        }
    }

    private void editSource() {
        error.setVisibility(View.GONE);
        if (source.getVisibility()==View.VISIBLE) {
            source.setVisibility(View.GONE);
            source.setText("");
            hideKeyboard();
            if (!raw.isEmpty()) { ready(); return; }
            paste.setVisibility(View.VISIBLE);
            manual.setText(tr("Ввести вручную","Enter manually"));
            confirm.setVisibility(View.GONE);
            return;
        }
        source.setText(raw);
        preview.setVisibility(View.GONE);
        source.setVisibility(View.VISIBLE);
        manual.setText(tr("Отмена","Cancel"));
        confirm.setText(tr("Продолжить","Continue"));
        confirm.setVisibility(View.VISIBLE);
        paste.setVisibility(View.GONE);
        keyboard(source);
    }

    private void prepare(String text) {
        String value=text.trim();
        if (value.isEmpty()) {
            problem(tr("Введите ссылку или конфигурацию","Enter a link or configuration"));
            return;
        }
        if (value.length()>8*1024*1024) {
            problem(tr("Слишком большой текст","Input is too large"));
            return;
        }
        String lower=value.substring(0,Math.min(10,value.length())).toLowerCase(Locale.ROOT);
        if (lower.startsWith("mecta:") || lower.startsWith("incy:")) {
            busy(true);
            owner.send(21,value);
        } else if (lower.startsWith("http://") || lower.startsWith("https://")) {
            provider(value,"");
        } else {
            raw=value;
            url="";
            suggested=tr("Мои серверы","My servers");
            preview.setText(value.startsWith("{") || value.startsWith("[") ?
                tr("Конфигурация JSON","JSON configuration") : tr("Конфигурация сервера","Server configuration"));
            ready();
        }
    }

    void provider(String address,String title) {
        busy(false);
        try {
            URL parsed=new URL(address);
            if (parsed.getHost().isEmpty() || parsed.getUserInfo()!=null ||
                !(parsed.getProtocol().equals("https") || parsed.getProtocol().equals("http")) ||
                address.indexOf('\\')>=0 || address.indexOf('\n')>=0 || address.indexOf('\r')>=0)
                throw new IllegalArgumentException();
            raw=url=address;
            suggested=title.isEmpty() ? parsed.getHost() : title;
            preview.setText(parsed.getProtocol()+"://"+parsed.getAuthority());
            ready();
        } catch(Exception e) {
            problem(tr("Проверьте адрес подписки","Check the subscription address"));
        }
    }

    private void ready() {
        hideKeyboard();
        source.setText("");
        source.setVisibility(View.GONE);
        preview.setVisibility(View.VISIBLE);
        error.setVisibility(View.GONE);
        name.setHint(suggested);
        paste.setText(tr("Заменить из буфера","Replace from clipboard"));
        paste.setTag(1);
        paste.setVisibility(View.VISIBLE);
        manual.setText(tr("Изменить источник","Change source"));
        confirm.setVisibility(View.VISIBLE);
        confirm.setText(tr("Добавить","Add"));
        scroll.post(()->scroll.scrollTo(0,body.getHeight()));
    }

    private void busy(boolean value) {
        working=value;
        source.setEnabled(!value);
        name.setEnabled(!value);
        paste.setEnabled(!value);
        manual.setEnabled(!value);
        confirm.setEnabled(!value);
        confirm.setAlpha(value ? .6f : 1f);
        if (value) confirm.setText(tr("Проверяем…","Checking…"));
        else confirm.setText(source.getVisibility()==View.VISIBLE ? tr("Продолжить","Continue") : tr("Добавить","Add"));
    }

    private void submit() {
        if (working) return;
        if (source.getVisibility()==View.VISIBLE) {
            prepare(source.getText().toString());
            return;
        }
        if (raw.isEmpty()) return;
        hideKeyboard();
        error.setVisibility(View.GONE);
        busy(true);
        try {
            String title=name.getText().toString().trim();
            JSONObject data=new JSONObject().put("name",title.isEmpty()?suggested:title).put("url",url);
            if (url.isEmpty()) owner.send(4,data.put("body",raw).toString());
            else owner.fetch(data,false);
        } catch(Exception e) {
            result(tr("Не удалось добавить подписку","Could not add subscription"));
        }
    }

    private void problem(String text) {
        error.setText(text);
        error.setVisibility(View.VISIBLE);
        scroll.post(()->scroll.scrollTo(0,body.getHeight()));
    }

    void result(String message) {
        if (message.isEmpty()) { dismiss(); return; }
        busy(false);
        problem(message);
    }
}
