"""Build an offline viewer from the checked-in Windows samples. Python 3.11+."""
import base64
import json
from pathlib import Path

root = Path(__file__).resolve().parents[1]
results = json.loads((root / "docs/benchmarks.json").read_text("utf8"))
out = root / "dist/PX-Shell-benchmarks.html"
out.parent.mkdir(exist_ok=True)
for row in results.values():
    for key, count in [("start_ms", 7), ("handshake_ms", 7), ("responses_ms", 140), ("ping_ms", 140)]:
        assert len(row[key]) == count and all(isinstance(x, (int, float)) and x > 0 for x in row[key])
html = r"""<!doctype html>
<html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>PX Shell · Windows 性能实测</title>
<style>
*{box-sizing:border-box}body{margin:0;color:#ebefff;background:#101221;font:14px/1.65 "Microsoft YaHei UI",sans-serif}
main{max-width:1120px;margin:auto;padding:26px 26px 44px}
header{position:relative;border:1px solid #48405e;padding:24px 28px;isolation:isolate;overflow:hidden;background:#141932}
header:before,header:after{content:"";position:absolute;inset:0;z-index:-1}
header:before{background:url(data:image/png;base64,@SKY@) center/cover;image-rendering:pixelated}
header:after{background:linear-gradient(90deg,#161932 0%,#161932ee 25%,#16193280 46%,transparent 75%)}
h1,h2,p{margin:0}h1{font-size:29px;letter-spacing:1px;line-height:1.35;margin:6px 0 9px}h2{font-size:17px}
strong,small,code,b{font-family:Consolas,monospace}small,strong{color:#7ceacc;font-size:13px;letter-spacing:1px}
nav,footer,summary,.heading{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
nav{margin:18px 0 14px}nav span{margin-right:auto}nav span,p,footer{color:#aab7d5}header p{color:#e4e6ff;font-size:13px}
button{background:#212641;color:#dae2fc;border:1px solid #424865;border-radius:4px;padding:7px 15px;cursor:pointer;font:inherit}
button:hover{border-color:#70ead1}button[aria-pressed=true]{background:#70ead1;color:#11142b;font-weight:bold}
#panels{display:grid;grid-template-columns:repeat(2,1fr);gap:14px}
section,details{border:1px solid #343a56;background:#1b2036;padding:18px 21px;border-radius:5px}
.heading small{margin-left:auto;color:#9da8ca;font-size:12px}
section p{font-size:13px;margin:6px 0 14px}
.line{display:grid;grid-template-columns:85px 1fr 86px;gap:10px;align-items:center;height:36px}
.line span{font-weight:600}.line b{text-align:right;font-size:16px;color:var(--series)}
.track{height:13px;background:#11152a}.bar{height:100%;background:repeating-linear-gradient(90deg,var(--series) 0 7px,transparent 7px 9px);min-width:2px}
summary{cursor:pointer;font-weight:bold;color:#b6b0ff}summary:before{content:"＋"}details[open] summary:before{content:"−"}
details{margin-top:14px;padding:12px 21px}details p{margin:8px 0}code{display:block;word-break:break-all;max-height:110px;overflow:auto;color:#bac6e2}
footer{font-size:12px;margin:16px 0}footer img{width:28px;image-rendering:pixelated}footer span{flex:1}
@media(max-width:760px){#panels{grid-template-columns:1fr}main{padding:14px}nav span{width:100%}.line{grid-template-columns:75px 1fr 73px}header{padding:16px}h1{font-size:23px}}
</style>
<main>
<header><strong>PX SHELL &nbsp; / &nbsp; v0.5.0</strong><h1>Windows 终端性能实测</h1>
<p>Windows 10 22H2 · i5-12600KF · 本机 SSH 回环</p></header>
<nav><span>耗时越短越好 · 毫秒（ms） · 每项单独定标</span>
<button data-mode="median" aria-pressed="true">中位数</button><button data-mode="min">最短</button><button data-mode="max">最长</button><button data-mode="p95">P95</button></nav>
<div id="panels" aria-live="polite"></div>
<details><summary>查看测量方法和每轮数据</summary>
<p>2026-12-22　PX Shell 0.5.0、FinalShell 4.2.4.2、PuTTY 0.85。预热后各测 7 次。每次连接的两类请求各去掉首轮，再记录 20 次。P95 按升序取第 ⌈0.95 × 样本量⌉ 个值，小样本下与最大值相同。系统缓存保留，PuTTY 启动计至配置窗口。终端响应不含显示器刷新。</p><div id="raw"></div></details>
<footer><img alt="" src="data:image/png;base64,@CAT@"><span>本机未测 Xshell。回环指标仅供同机对照，真实服务器负载、网络和登录方式会影响结果。</span></footer>
</main>
<script>
const data=@RESULTS@;
const specs=[
 ['start_ms','主窗口启动','从启动进程到可见主窗口响应 Windows 消息。'],
 ['handshake_ms','SSH 建连','从服务端接受连接到交互式终端就绪。'],
 ['ping_ms','SSH 请求往返','已连接会话对 SSH 全局请求的应答耗时。'],
 ['responses_ms','终端响应','收到一行文本和光标位置查询后，终端返回位置。']];
const colors=['#70ead1','#ffb572','#bda8ff'];
const fmt=(x,n)=>(x+1e-10).toLocaleString('en-US',{useGrouping:false,minimumFractionDigits:n,maximumFractionDigits:n});
function render(mode){
 const el=document.querySelector('#panels');el.replaceChildren();
 document.querySelectorAll('button').forEach(b=>b.setAttribute('aria-pressed',b.dataset.mode===mode));
 for(const [key,title,hint] of specs){
  const values=Object.entries(data).map(([name,row])=>{
    const a=[...row[key]].sort((a,b)=>a-b),n=a.length;
    const number={median:(a[Math.floor(n/2)]+a[Math.ceil(n/2)-1])/2,p95:a[Math.ceil(.95*n)-1],min:a[0],max:a[n-1]}[mode];
    return {name,number,n}
  });
  const max=Math.max(...values.map(v=>v.number)),box=document.createElement('section');
  box.innerHTML='<div class="heading"><h2>'+title+'</h2><small>N = '+values[0].n+'</small></div><p>'+hint+'</p>';
  values.forEach(({name,number,n},i)=>{
    const line=document.createElement('div');line.className='line';line.style.setProperty('--series',colors[i]);
    line.innerHTML='<span></span><div class="track"><div class="bar"></div></div><b>'+fmt(number,n===7?2:3)+'</b>';
    line.querySelector('span').textContent=name;line.querySelector('.bar').style.width=(100*number/max)+'%';box.append(line)
  });el.append(box)
 }
}
for(const [key,title] of specs){
 const d=document.createElement('details');d.innerHTML='<summary>'+title+'</summary>';
 for(const [name,row] of Object.entries(data)){
  const c=document.createElement('code');c.textContent=name+'   '+row[key].join(' · ');d.append(c)
 }
 document.querySelector('#raw').append(d)
}
document.querySelectorAll('button').forEach(b=>b.onclick=()=>render(b.dataset.mode));render('median');
</script></html>"""
for token, filename in [("@SKY@", "sky0.png"), ("@CAT@", "cat.png")]:
    html = html.replace(token, base64.b64encode((root / "assets" / filename).read_bytes()).decode())
out.write_text(html.replace("@RESULTS@", json.dumps(results, allow_nan=False).replace("<", "\\u003c")), "utf8")
print(out)
