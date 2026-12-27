//! Small scripts run in pages.

#[cfg(target_os = "linux")]
use crate::address;
use serde_json::{json, Value};

/// The video that matters most on a page: playing first, then the largest.
#[cfg(windows)]
const BEST: &str = "const s=v=>(v.paused?0:1e9)+v.clientWidth*v.clientHeight;const v=[...document.querySelectorAll('video')].filter(v=>v.videoWidth).sort((a,b)=>s(b)-s(a))[0];";

#[cfg(windows)]
pub const UNFLOAT: &str = "(async()=>{if(!document.pictureInPictureElement)return 'none';await document.exitPictureInPicture();return 'closed'})()";

#[cfg(windows)]
pub fn float() -> String {
    format!("(async()=>{{{BEST}if(!v)return 'none';await v.requestPictureInPicture();return 'opened'}})()")
}

/// Leaving a tab floats its video only if it is really being watched: playing, with sound, and not tiny.
#[cfg(windows)]
pub fn watched() -> String {
    format!("(()=>{{{BEST}return !v||v.paused||v.muted||!v.volume||v.clientWidth<250||document.pictureInPictureElement?'none':'watched'}})()")
}

/// The page goes to an address itself, so the site sees who sent it. Only while it is still the page that was meant, or
/// the engine's own error page, which belongs to nobody.
#[cfg(windows)]
pub fn leave_for(url: &str, host: &str) -> String {
    format!("(()=>{{if(location.hostname!=={}&&location.protocol!=='chrome-error:')return 'other';location.href={};return 'left'}})()", json!(host), json!(url))
}

/// Something typed and not sent, or a call going on: the page would lose it by being put away. An editor that has text
/// counts as typed in, since what it started with can't be told. Frames of other sites can't be looked into.
pub const BUSY: &str = "(()=>{const busy=d=>{if(d.designMode==='on')return true;for(const e of d.querySelectorAll('input,textarea'))if(!['hidden','submit','button','reset','checkbox','radio','range','color'].includes(e.type)&&e.value!==e.defaultValue&&e.value)return true;for(const e of d.querySelectorAll('[contenteditable]'))if(e.isContentEditable&&e.innerText.trim())return true;for(const v of d.querySelectorAll('video,audio'))if(v.srcObject&&!v.paused)return true;for(const f of d.querySelectorAll('iframe,frame'))if(f.contentDocument&&busy(f.contentDocument))return true;return false};return busy(document)?'busy':'idle'})()";

pub const READ: &str = r#"(()=>{const old=document.getElementById('drift-reader');if(old){old.remove();document.documentElement.style.overflow='';return 'closed'}
const score=new Map();for(const p of document.querySelectorAll('p')){const n=p.innerText.trim().length;if(n<40||p.closest('nav,aside,footer,header,form'))continue;let e=p.parentElement,k=1;for(let i=0;e&&e!==document.body&&i<3;i++){score.set(e,(score.get(e)||0)+n*k);k*=.6;e=e.parentElement}}
const best=[...score].sort((a,b)=>b[1]-a[1])[0];if(!best||best[1]<500)return 'none';
const art=best[0].cloneNode(true);art.querySelectorAll('script,style,noscript,iframe,form,button,input,select,textarea,nav,aside,svg,video,audio,object,embed,link,[hidden],[aria-hidden=true],[role=navigation],[role=complementary]').forEach(e=>e.remove());
for(const e of [art,...art.querySelectorAll('*')])for(const a of [...e.attributes])if(!['href','src','srcset','alt','colspan','rowspan'].includes(a.name))e.removeAttribute(a.name);
const host=document.createElement('div');host.id='drift-reader';host.style.cssText='position:fixed;inset:0;z-index:2147483647;overflow:auto';const root=host.attachShadow({mode:'open'});
const css=new CSSStyleSheet();css.replaceSync(':host{background:#fbfaf7;color:#222;color-scheme:light dark}main{max-width:680px;margin:0 auto;padding:72px 28px 120px;font:19px/1.65 Georgia,serif;overflow-wrap:anywhere}h1{font-size:38px;line-height:1.2;margin:0 0 8px}small{font:14px Segoe UI,sans-serif;opacity:.6;display:block;margin-bottom:36px}img{max-width:100%;height:auto;border-radius:6px}a{color:inherit;text-underline-offset:3px}pre{overflow:auto;font-size:15px}table{font-size:15px;border-collapse:collapse;max-width:100%}td,th{padding:4px 8px;text-align:left}@media(prefers-color-scheme:dark){:host{background:#1b1c1e;color:#ddd}}');root.adoptedStyleSheets=[css];
const main=document.createElement('main'),h=document.createElement('h1'),s=document.createElement('small');const h1=document.querySelector('h1');h.textContent=h1&&h1.innerText.trim()||document.title;s.textContent=location.hostname;art.querySelectorAll('h1').forEach(e=>e.remove());main.append(h,s,art);root.append(main);
document.documentElement.append(host);document.documentElement.style.overflow='hidden';host.tabIndex=-1;host.focus();return 'opened'})()"#;

/// Lets the user click something away. Returns a CSS selector for it, or nothing if cancelled.
pub const PICK: &str = "new Promise(done=>{if(window.driftPick)window.driftPick();const box=document.createElement('div');box.style.cssText='position:fixed;z-index:2147483647;pointer-events:none;background:rgba(43,89,195,.22);outline:2px solid #2b59c3;border-radius:4px;display:none';document.documentElement.append(box);let el=null;
const find=e=>{el=document.elementFromPoint(e.clientX,e.clientY);if(!el||el===document.body||el===document.documentElement){el=null;box.style.display='none';return}const r=el.getBoundingClientRect();Object.assign(box.style,{display:'block',left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'})};
const path=e=>{const parts=[];while(e&&e!==document.body&&e!==document.documentElement){if(e.id&&document.querySelectorAll('#'+CSS.escape(e.id)).length===1){parts.unshift('#'+CSS.escape(e.id));return parts.join('>')}let n=1,p=e;while(p=p.previousElementSibling)if(p.localName===e.localName)n++;parts.unshift(CSS.escape(e.localName)+':nth-of-type('+n+')');e=e.parentElement}return 'body>'+parts.join('>')};
const stop=e=>{e.preventDefault();e.stopImmediatePropagation()};const end=v=>{for(const [n,f] of on)removeEventListener(n,f,true);box.remove();window.driftPick=null;done(v)};
const on=[['mousemove',find],['mousedown',stop],['mouseup',stop],['pointerdown',stop],['pointerup',stop],['click',e=>{stop(e);find(e);end(el?path(el):'')}],['keydown',e=>{if(e.key==='Escape'){stop(e);end('')}}]];for(const [n,f] of on)addEventListener(n,f,true);window.driftPick=()=>end('')})";

/// Runs before each page draws, so hidden things are never seen.
#[cfg(windows)]
pub fn hide(map: &str) -> String {
    format!("(()=>{{const l=({map})[location.hostname];if(!l)return;const s=new CSSStyleSheet();for(const q of l)try{{s.insertRule(q+'{{display:none!important}}')}}catch(e){{}}document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]}})()")
}

pub const PRIVACY_SIGNAL: &str = "try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true})}catch(e){}";

/// Cleans a link as it is clicked. The page still makes the request itself, so the site it goes to sees where it came from.
#[cfg(target_os = "linux")]
pub fn clean_links() -> String {
    format!("{{const ids=new Set({}),signed=new Set({});{CLEAN_LINKS}}}", json!(address::CLICK_IDS), json!(address::SIGNED))
}
#[cfg(target_os = "linux")]
const CLEAN_LINKS: &str = "const clean=e=>{const a=e.composedPath().find(n=>n.localName==='a');if(!a||typeof a.href!=='string'||!/^https?:/.test(a.href))return;\
const [page,...rest]=a.href.split('#'),at=page.indexOf('?');if(at<0)return;const all=page.slice(at+1).split('&'),name=p=>p.split('=')[0].toLowerCase();\
if(all.some(p=>signed.has(name(p))))return;const kept=all.filter(p=>!ids.has(name(p)));if(kept.length===all.length)return;\
a.href=page.slice(0,at)+(kept.length?'?'+kept.join('&'):'')+(rest.length?'#'+rest.join('#'):'')};addEventListener('click',clean,true);addEventListener('auxclick',clean,true)";

/// Tells Drift about single keys the page doesn't use itself. It runs in a world of its own, so the page can't reach `driftKey`.
pub fn single_keys(keys: &Value) -> String {
    format!("globalThis.driftKeys=new Set({keys});{SINGLE_KEYS}")
}
const SINGLE_KEYS: &str = "if(!globalThis.driftOn){globalThis.driftOn=true;addEventListener('keydown',e=>{if(!e.isTrusted||e.repeat||e.isComposing||e.defaultPrevented||e.ctrlKey||e.altKey||e.metaKey)return;const k=(e.shiftKey?'Shift+':'')+(e.key===' '?'Space':e.key.length===1?e.key.toUpperCase():e.key);if(!driftKeys.has(k))return;const t=e.composedPath()[0];if(t.isContentEditable||t.closest&&t.closest('input,textarea,select,button,a,summary,video,audio,[role=textbox],[role=button],[role=application],[contenteditable]')&&k!=='Backspace'&&k!=='Shift+Backspace'||t.closest&&t.closest('input:not([type=button],[type=checkbox],[type=radio],[type=submit]),textarea,select,[role=textbox]'))return;e.preventDefault();driftKey(k)})}";
