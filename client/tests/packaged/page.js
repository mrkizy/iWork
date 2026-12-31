// Runs in an isolated WebKit content world. Operate only on rendered controls.
const visible = el => !!el && !el.closest("[hidden],[inert]") &&
  el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
const label = el => el.getAttribute("aria-label") || el.getAttribute("title") ||
  el.labels?.[0]?.querySelector(".iw-field__label")?.innerText ||
  el.placeholder || el.innerText?.trim().replace(/\s+/g, " ") || "";
const controls = () => Array.from(document.querySelectorAll(
  "button,input,select,textarea,summary,a,[role=button],[role=switch],[role=option]"
)).filter(visible);
const describe = el => {
  const rect = el.getBoundingClientRect();
  return {
    tag: el.localName, name: label(el).slice(0,240), type: el.type || "",
    checked: !!el.checked, selected: el.getAttribute("aria-selected"),
    disabled: !!el.disabled, value: String(el.value ?? "").slice(0,1200),
    options: el.options ? [...el.options].map(o=>[o.text,o.value,o.disabled]) : [],
    focus: document.activeElement===el, xywh: [rect.x,rect.y,rect.width,rect.height].map(Math.round),
  };
};
const find = () => {
  const items = controls().filter(el =>
    (!step.tag || step.tag === el.localName) &&
    (!step.name || (step.partial ? label(el).includes(step.name) : label(el)===step.name))
  );
  if (!items.length || (!step.n && items.length!==1))
    throw Error("控件匹配数 "+items.length+" · "+step.name);
  const el=items[(step.n || 1)-1];
  if (!el || el.disabled) throw Error("找不到可用控件 · "+step.name);
  el.scrollIntoView({block:"nearest",inline:"nearest"});
  return el;
};
const tick = () => new Promise(resolve => setTimeout(resolve,90));
switch(step.op){
  case "dump":break;
  case "click":{
    const el=find();
    el.focus();
    el.click();
    break;
  }
  case "select":
  case "fill":{
    const el=find();
    if(!["select","textarea","input"].includes(el.localName))throw Error("控件不支持输入");
    el.focus();
    if(el.options && ![...el.options].some(o=>!o.disabled && o.value===step.value))
      throw Error("不支持的选项");
    el.value=step.value;
    el.dispatchEvent(new Event("input",{bubbles:true}));
    el.dispatchEvent(new Event("change",{bubbles:true}));
    break;
  }
  case "key":{
    const el=step.name?find():document.activeElement;
    el.focus();
    el.dispatchEvent(new KeyboardEvent("keydown",{key:step.value,bubbles:true,cancelable:true,
      metaKey:!!step.meta,ctrlKey:!!step.ctrl,shiftKey:!!step.shift,altKey:!!step.alt}));
    break;
  }
  case "blur":document.activeElement?.blur();break;
  case "paste":{
    const el=find();
    if(el.localName!=="textarea")throw Error("需要文本输入框");
    el.focus();
    const dt=new DataTransfer();
    dt.items.add(new File([Uint8Array.from(atob(step.bytes),c=>c.charCodeAt(0))],step.filename,{type:step.mime}));
    el.dispatchEvent(new ClipboardEvent("paste",{bubbles:true,cancelable:true,clipboardData:dt}));
    break;
  }
  default:throw Error("未知界面操作");
}
if(step.op!=="dump")await tick();
return {text:document.body.innerText.slice(0,60000),controls:controls().map(describe),
  size:[innerWidth,innerHeight],overflow:[document.body.scrollWidth,document.body.scrollHeight]};
