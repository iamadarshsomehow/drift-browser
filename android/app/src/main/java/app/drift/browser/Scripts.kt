package app.drift.browser

import org.json.JSONArray

/** Small scripts run in pages. They share the page's world, so nothing they answer is trusted and nothing secret goes in. */
object Scripts {
    const val PRIVACY_SIGNAL = "try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true,enumerable:true})}catch(e){}"

    /** Cleans a link as it is tapped. The page still makes the request itself, so the site it goes to sees where it came from. */
    val CLICK_IDS = "(()=>{const ids=new Set(${JSONArray(Address.CLICK_IDS)}),signed=new Set(${JSONArray(Address.SIGNED)});" +
        "addEventListener('click',e=>{const a=e.composedPath().find(n=>n.localName==='a');if(!a||typeof a.href!=='string'||!/^https?:/.test(a.href))return;" +
        "const [page,...rest]=a.href.split('#'),at=page.indexOf('?');if(at<0)return;const all=page.slice(at+1).split('&'),name=p=>p.split('=')[0].toLowerCase();" +
        "if(all.some(p=>signed.has(name(p))))return;const kept=all.filter(p=>!ids.has(name(p)));if(kept.length===all.length)return;" +
        "a.href=page.slice(0,at)+(kept.length?'?'+kept.join('&'):'')+(rest.length?'#'+rest.join('#'):'')},true)})()"

    /** A page asked for its desktop version is laid out as wide as one. */
    const val DESKTOP = "if(top===self)addEventListener('DOMContentLoaded',()=>{let m=document.querySelector('meta[name=viewport]');if(!m){m=document.createElement('meta');m.name='viewport';document.head.append(m)}m.content='width=1100'})"

    /** Only ever given the selectors of the site it runs on. */
    fun hide(selectors: List<String>) = "(()=>{const s=new CSSStyleSheet();for(const q of ${JSONArray(selectors)})try{s.insertRule(q+'{display:none!important}')}catch(e){}document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]})()"

    /** Marks what lies at a point (fractions of what is on screen), or `up` steps around it, and answers with a selector for it. */
    fun pick(x: Float, y: Float, up: Int) = """(()=>{document.getElementById('drift-pick')?.remove();const v=visualViewport;
let e=document.elementFromPoint($x*v.width+v.offsetLeft,$y*v.height+v.offsetTop);const end=n=>!n||n===document.body||n===document.documentElement;
for(let i=0;i<$up&&!end(e)&&!end(e.parentElement);i++)e=e.parentElement;if(end(e))return '';const r=e.getBoundingClientRect(),b=document.createElement('div');b.id='drift-pick';
b.style.cssText='position:fixed;z-index:2147483647;pointer-events:none;background:rgba(43,89,195,.22);outline:2px solid #2b59c3;border-radius:4px;left:'+r.left+'px;top:'+r.top+'px;width:'+r.width+'px;height:'+r.height+'px';
const parts=[];while(!end(e)){if(e.id&&document.querySelectorAll('#'+CSS.escape(e.id)).length===1){parts.unshift('#'+CSS.escape(e.id));document.documentElement.append(b);return parts.join('>')}
let n=1,p=e;while(p=p.previousElementSibling)if(p.localName===e.localName)n++;parts.unshift(CSS.escape(e.localName)+':nth-of-type('+n+')');e=e.parentElement}
document.documentElement.append(b);return 'body>'+parts.join('>')})()"""
    const val UNPICK = "document.getElementById('drift-pick')?.remove()"

    /** Something typed and not sent, or a call going on: the page would lose it by being put away. */
    const val BUSY = "(()=>{const busy=d=>{if(d.designMode==='on')return true;for(const e of d.querySelectorAll('input,textarea'))if(!['hidden','submit','button','reset','checkbox','radio','range','color'].includes(e.type)&&e.value!==e.defaultValue&&e.value)return true;for(const e of d.querySelectorAll('[contenteditable]'))if(e.isContentEditable&&e.innerText.trim())return true;for(const v of d.querySelectorAll('video,audio'))if(!v.paused)return true;for(const f of d.querySelectorAll('iframe,frame'))if(f.contentDocument?busy(f.contentDocument):d.activeElement===f)return true;return false};return busy(document)?'busy':'idle'})()"

    /** Opens reading mode, or closes it. */
    const val READ = """(()=>{const old=document.getElementById('drift-reader');if(old){old.remove();document.documentElement.style.overflow='';return 'closed'}
const score=new Map();for(const p of document.querySelectorAll('p')){const n=p.innerText.trim().length;if(n<40||p.closest('nav,aside,footer,header,form'))continue;let e=p.parentElement,k=1;for(let i=0;e&&e!==document.body&&i<3;i++){score.set(e,(score.get(e)||0)+n*k);k*=.6;e=e.parentElement}}
const best=[...score].sort((a,b)=>b[1]-a[1])[0];if(!best||best[1]<500)return 'none';
const art=best[0].cloneNode(true);art.querySelectorAll('script,style,noscript,iframe,form,button,input,select,textarea,nav,aside,svg,video,audio,object,embed,link,[hidden],[aria-hidden=true],[role=navigation],[role=complementary]').forEach(e=>e.remove());
for(const e of [art,...art.querySelectorAll('*')])for(const a of [...e.attributes])if(!['href','src','srcset','alt','colspan','rowspan'].includes(a.name))e.removeAttribute(a.name);
const host=document.createElement('div');host.id='drift-reader';host.style.cssText='position:fixed;inset:0;z-index:2147483647;overflow:auto;outline:none';const root=host.attachShadow({mode:'open'});
const css=new CSSStyleSheet();css.replaceSync(':host{background:#fbfaf7;color:#222;color-scheme:light dark}main{max-width:680px;margin:0 auto;padding:36px 22px 96px;font:18px/1.65 Georgia,serif;overflow-wrap:anywhere}h1{font-size:29px;line-height:1.2;margin:0 0 8px}small{font:14px sans-serif;opacity:.7;display:block;margin-bottom:28px}img{max-width:100%;height:auto;border-radius:6px}a{color:inherit;text-underline-offset:3px}pre{overflow:auto;font-size:14px}table{font-size:15px;border-collapse:collapse;display:block;overflow:auto}td,th{padding:4px 8px;text-align:left}@media(prefers-color-scheme:dark){:host{background:#1b1c1e;color:#ddd}}');root.adoptedStyleSheets=[css];
const main=document.createElement('main'),h=document.createElement('h1'),s=document.createElement('small');const h1=document.querySelector('h1');h.textContent=h1&&h1.innerText.trim()||document.title;s.textContent=location.hostname;art.querySelectorAll('h1').forEach(e=>e.remove());main.append(h,s,art);root.append(main);
document.documentElement.append(host);document.documentElement.style.overflow='hidden';host.tabIndex=-1;host.focus();return 'opened'})()"""
}
