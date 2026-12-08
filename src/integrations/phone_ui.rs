//! Modernized Liquid Glass Mobile Web UI for WinDock PC Deck & Phone Share
//! Matches store_04 & web_03 aesthetic + Apple-style 6-digit PIN pairing lock screen!

pub fn render_pin_lock_html(pc_name: &str, default_tab: &str) -> String {
    format!(
        r##"<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no,viewport-fit=cover">
<meta name="theme-color" content="#09090b"><meta name="apple-mobile-web-app-capable" content="yes">
<title>WinDock · Unlock</title>
<style>
:root{{--bg:#09090b;--card:rgba(24,24,29,.84);--stroke:rgba(255,255,255,.10);--pri:#f5f5f7;--sec:#8e8e98;--acc:#c3a6ff;--err:#ff453a}}
*{{box-sizing:border-box;-webkit-tap-highlight-color:transparent;user-select:none}}
html,body{{margin:0;height:100%;background:radial-gradient(120% 80% at 50% 0%,rgba(195,166,255,.14),transparent 55%),var(--bg);color:var(--pri);font-family:-apple-system,BlinkMacSystemFont,"SF Pro Display","Inter",system-ui,sans-serif;overflow:hidden}}
.wrap{{height:100%;display:flex;flex-direction:column;align-items:center;justify-content:space-between;padding:max(28px,env(safe-area-inset-top)) 24px max(28px,env(safe-area-inset-bottom))}}
.pill{{display:inline-flex;align-items:center;gap:8px;padding:7px 14px;border-radius:999px;background:rgba(255,255,255,.06);border:1px solid var(--stroke);font-size:12px;font-weight:600;letter-spacing:.02em;backdrop-filter:blur(20px)}}
.dot-live{{width:7px;height:7px;border-radius:2px;background:#64d2ff;box-shadow:0 0 10px #64d2ff}}
.head{{text-align:center;margin-top:10px}}
.lock-ic{{width:48px;height:48px;margin:0 auto 14px;border-radius:16px;background:rgba(255,255,255,.07);border:1px solid var(--stroke);display:flex;align-items:center;justify-content:center}}
h1{{margin:0 0 6px;font-size:22px;font-weight:700;letter-spacing:-.02em}}
.sub{{margin:0;font-size:13.5px;color:var(--sec)}}
.dots{{display:flex;gap:14px;justify-content:center;margin:26px 0 10px}}
.d{{width:14px;height:14px;border-radius:50%;border:1.5px solid rgba(255,255,255,.28);transition:all .16s ease}}
.d.on{{background:#fff;border-color:#fff;transform:scale(1.12);box-shadow:0 0 14px rgba(255,255,255,.45)}}
.d.err{{border-color:var(--err);background:var(--err)}}
@keyframes shake{{0%,100%{{transform:translateX(0)}}20%,60%{{transform:translateX(-8px)}}40%,80%{{transform:translateX(8px)}}}}
.shake{{animation:shake .34s ease}}
.msg{{height:18px;font-size:12.5px;color:var(--err);text-align:center;font-weight:500}}
.pad{{display:grid;grid-template-columns:repeat(3,1fr);gap:14px;width:100%;max-width:296px;margin-top:8px}}
.k{{height:68px;border-radius:22px;background:var(--card);border:1px solid var(--stroke);color:var(--pri);font-size:26px;font-weight:500;display:flex;align-items:center;justify-content:center;backdrop-filter:blur(18px);transition:transform .08s,background .12s;cursor:pointer}}
.k:active{{transform:scale(.93);background:rgba(255,255,255,.18)}}
.k.fn{{font-size:14px;color:var(--sec);background:rgba(255,255,255,.03)}}
.foot{{font-size:11.5px;color:rgba(255,255,255,.35);text-align:center}}
</style></head><body>
<div class="wrap">
  <div class="pill"><span class="dot-live"></span><span>{pc}</span></div>
  <div style="width:100%;display:flex;flex-direction:column;align-items:center">
    <div class="head">
      <div class="lock-ic"><svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="#f5f5f7" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="11" width="16" height="10" rx="3"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg></div>
      <h1>Enter Pairing PIN</h1>
      <p class="sub">Check the 6-digit PIN on WinDock</p>
    </div>
    <div class="dots" id="dots"><div class="d"></div><div class="d"></div><div class="d"></div><div class="d"></div><div class="d"></div><div class="d"></div></div>
    <div class="msg" id="msg"></div>
    <div class="pad" id="pad">
      <button class="k" data-n="1">1</button><button class="k" data-n="2">2</button><button class="k" data-n="3">3</button>
      <button class="k" data-n="4">4</button><button class="k" data-n="5">5</button><button class="k" data-n="6">6</button>
      <button class="k" data-n="7">7</button><button class="k" data-n="8">8</button><button class="k" data-n="9">9</button>
      <button class="k fn" data-fn="clr">Clear</button><button class="k" data-n="0">0</button><button class="k fn" data-fn="del">⌫</button>
    </div>
  </div>
  <div class="foot">Encrypted LAN session · Protected by PIN & rate limit</div>
</div>
<script>
let pin='',busy=false;
const dots=[...document.querySelectorAll('.d')],dotsEl=document.getElementById('dots'),msg=document.getElementById('msg');
function devName(){{
  const ua=navigator.userAgent;
  if(/iPhone/i.test(ua))return 'iPhone';
  if(/iPad/i.test(ua))return 'iPad';
  if(/Android/i.test(ua))return 'Android phone';
  return 'Mobile browser';
}}
function paint(err){{
  dots.forEach((d,i)=>{{d.className='d'+(i<pin.length?' on':'')+(err?' err':'');}});
}}
async function submitPin(){{
  busy=true;msg.textContent='';
  try{{
    const r=await fetch('/api/auth',{{method:'POST',headers:{{'Content-Type':'application/json','X-WinDock-Client':'1'}},body:JSON.stringify({{pin,device:devName()}})}});
    const j=await r.json().catch(()=>({{}}));
    if(r.ok&&j.ok&&j.pair_id){{
      msg.style.color='#64d2ff';
      msg.textContent='Approve this phone on your PC…';
      for(let k=0;k<90;k++){{
        await new Promise(res=>setTimeout(res,700));
        const pr=await fetch('/api/pair-status?id='+encodeURIComponent(j.pair_id),{{cache:'no-store'}});
        const pj=await pr.json().catch(()=>({{}}));
        if(pj.status==='approved'){{location.replace('/{tab}');return;}}
        if(pj.status==='denied'){{
          msg.style.color='var(--err)';msg.textContent='Pairing declined on PC';
          pin='';paint(false);busy=false;return;
        }}
      }}
      msg.style.color='var(--err)';msg.textContent='Approval timed out';
      pin='';paint(false);busy=false;return;
    }}
    msg.style.color='var(--err)';
    paint(true);dotsEl.classList.remove('shake');void dotsEl.offsetWidth;dotsEl.classList.add('shake');
    msg.textContent=j.error||(r.status===429?'Too many attempts, wait 60s':'Incorrect PIN');
    setTimeout(()=>{{pin='';paint(false);busy=false;}},480);
  }}catch(e){{msg.style.color='var(--err)';msg.textContent='Connection lost';pin='';paint(false);busy=false;}}
}}
document.getElementById('pad').addEventListener('click',e=>{{
  const b=e.target.closest('button');if(!b||busy)return;
  if(navigator.vibrate)navigator.vibrate(10);
  if(b.dataset.n!==undefined&&pin.length<6){{pin+=b.dataset.n;paint(false);if(pin.length===6)submitPin();}}
  else if(b.dataset.fn==='del'){{pin=pin.slice(0,-1);paint(false);msg.textContent='';}}
  else if(b.dataset.fn==='clr'){{pin='';paint(false);msg.textContent='';}}
}});
window.addEventListener('keydown',e=>{{
  if(busy)return;
  if(e.key>='0'&&e.key<='9'&&pin.length<6){{pin+=e.key;paint(false);if(pin.length===6)submitPin();}}
  else if(e.key==='Backspace'){{pin=pin.slice(0,-1);paint(false);}}
}});
</script></body></html>"##,
        pc = html_esc(pc_name),
        tab = default_tab
    )
}

pub fn render_phone_control_html(pc_name: &str, default_tab: &str) -> String {
    format!(
        r##"<!doctype html><html lang="en"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no,viewport-fit=cover">
<meta name="theme-color" content="#09090b"><meta name="apple-mobile-web-app-capable" content="yes">
<title>WinDock · Remote</title>
<style>
:root{{--bg:#09090b;--card:rgba(24,24,29,.78);--card2:rgba(36,36,44,.75);--stroke:rgba(255,255,255,.10);--pri:#f5f5f7;--sec:#8f8f9a;--acc:#c3a6ff;--glow:rgba(48,209,88,.22)}}
*{{box-sizing:border-box;-webkit-tap-highlight-color:transparent}}
html,body{{margin:0;height:100%;background:var(--bg);color:var(--pri);font-family:-apple-system,BlinkMacSystemFont,"SF Pro Display","Inter",system-ui,sans-serif;overflow:hidden}}
.bg-glow{{position:fixed;inset:0;pointer-events:none;background:radial-gradient(95% 65% at 50% 18%,var(--glow),transparent 70%);transition:background .8s ease;z-index:0}}
.app{{position:relative;z-index:1;height:100%;display:flex;flex-direction:column;padding:max(14px,env(safe-area-inset-top)) 16px max(14px,env(safe-area-inset-bottom))}}
.topbar{{display:flex;align-items:center;justify-content:center;position:relative;height:36px;flex-shrink:0}}
.pc-pill{{display:inline-flex;align-items:center;gap:8px;padding:6px 14px;border-radius:999px;background:rgba(255,255,255,.07);border:1px solid var(--stroke);font-size:12px;font-weight:600;backdrop-filter:blur(20px)}}
.pc-dot{{width:7px;height:7px;border-radius:2px;background:#64d2ff;box-shadow:0 0 8px #64d2ff}}
.lock-btn{{position:absolute;right:0;top:2px;width:32px;height:32px;border-radius:11px;background:rgba(255,255,255,.06);border:1px solid var(--stroke);color:var(--sec);display:flex;align-items:center;justify-content:center;cursor:pointer}}
.lock-btn:active{{transform:scale(.92);color:#fff}}
.main{{flex:1;overflow-y:auto;padding:12px 0 14px;-webkit-overflow-scrolling:touch}}
.page{{display:none;height:100%}}.page.active{{display:flex;flex-direction:column}}

/* NOW PLAYING (exact store_04 phone view!) */
.now-wrap{{flex:1;display:flex;flex-direction:column;justify-content:center;align-items:center;gap:18px;padding:4px 8px}}
.art-box{{width:min(76vw,292px);aspect-ratio:1;border-radius:26px;background:linear-gradient(145deg,#1d2d24,#121216);border:1px solid rgba(255,255,255,.12);overflow:hidden;box-shadow:0 24px 60px rgba(0,0,0,.55);display:flex;align-items:center;justify-content:center}}
.art-box img{{width:100%;height:100%;object-fit:cover;display:block}}
.track{{text-align:center;width:100%;max-width:320px}}
.track-t{{font-size:21px;font-weight:700;letter-spacing:-.02em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
.track-a{{font-size:14px;color:var(--sec);margin-top:4px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
.seek-w{{width:100%;max-width:330px}}
.range{{-webkit-appearance:none;appearance:none;width:100%;height:5px;border-radius:99px;background:rgba(255,255,255,.18);outline:none}}
.range::-webkit-slider-thumb{{-webkit-appearance:none;width:14px;height:14px;border-radius:50%;background:#fff;box-shadow:0 2px 8px rgba(0,0,0,.45)}}
.times{{display:flex;justify-content:space-between;font-size:11px;color:var(--sec);font-variant-numeric:tabular-nums;margin-top:6px}}
.trans{{display:flex;align-items:center;justify-content:center;gap:26px}}
.tbtn{{width:52px;height:52px;border-radius:50%;border:1px solid var(--stroke);background:rgba(255,255,255,.07);color:#fff;display:flex;align-items:center;justify-content:center;cursor:pointer;transition:transform .08s}}
.tbtn:active{{transform:scale(.91)}}
.tbtn.play{{width:68px;height:68px;background:#fff;color:#0b0b0c;border:none;box-shadow:0 10px 28px rgba(255,255,255,.18)}}
.vol-row{{width:100%;max-width:330px;display:flex;align-items:center;gap:12px}}
.vol-btn{{width:34px;height:34px;border-radius:50%;border:1px solid var(--stroke);background:rgba(255,255,255,.06);color:#fff;display:flex;align-items:center;justify-content:center;flex-shrink:0}}
.vol-num{{width:30px;text-align:right;font-size:12px;color:var(--sec);font-variant-numeric:tabular-nums}}

/* TRACKPAD (exact web_03 right phone!) */
.pad-wrap{{flex:1;display:flex;flex-direction:column;gap:10px}}
#pad{{flex:1;min-height:260px;border-radius:24px;background:rgba(20,20,24,.92);border:1px solid var(--stroke);touch-action:none;display:flex;align-items:center;justify-content:center;flex-direction:column;gap:6px;color:rgba(255,255,255,.26);font-size:12.5px;position:relative;overflow:hidden}}
.pad-row{{display:flex;gap:8px;flex-shrink:0}}
.pbtn{{flex:1;height:54px;border-radius:16px;background:var(--card);border:1px solid var(--stroke);color:var(--pri);font-size:14px;font-weight:600;display:flex;align-items:center;justify-content:center;gap:6px;cursor:pointer}}
.pbtn:active{{background:rgba(255,255,255,.15);transform:scale(.97)}}
.pbtn.kbd{{flex:0 0 60px}}
.kbd-bar{{display:none;gap:8px;align-items:center;margin-bottom:2px}}.kbd-bar.open{{display:flex}}
.kbd-in{{flex:1;height:44px;border-radius:14px;background:var(--card);border:1px solid var(--acc);color:#fff;padding:0 14px;font-size:15px;outline:none}}

/* CARDS, APPS, MODES, PC */
.sec-h{{font-size:11px;font-weight:700;letter-spacing:.08em;color:var(--sec);text-transform:uppercase;margin:10px 4px 8px}}
.grid2{{display:grid;grid-template-columns:1fr 1fr;gap:10px}}
.grid3{{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}}
.tile{{background:var(--card);border:1px solid var(--stroke);border-radius:18px;padding:15px 12px;color:var(--pri);font-size:13.5px;font-weight:600;display:flex;flex-direction:column;align-items:flex-start;gap:8px;cursor:pointer;text-align:left;backdrop-filter:blur(16px)}}
.tile:active{{transform:scale(.96);background:rgba(255,255,255,.14)}}
.tile .sub{{font-size:11px;color:var(--sec);font-weight:500}}
.tile.on{{background:#fff;color:#0b0b0c;border-color:#fff}}.tile.on .sub{{color:#444}}
.seg{{display:flex;background:rgba(255,255,255,.06);border:1px solid var(--stroke);border-radius:14px;padding:3px;gap:4px;margin-bottom:12px}}
.seg button{{flex:1;height:34px;border:none;border-radius:11px;background:transparent;color:var(--sec);font-size:13px;font-weight:600;cursor:pointer}}
.seg button.on{{background:#fff;color:#0b0b0c}}
.card{{background:var(--card);border:1px solid var(--stroke);border-radius:18px;padding:14px;margin-bottom:10px}}
.file-row{{display:flex;justify-content:space-between;align-items:center;padding:11px 12px;border-radius:13px;background:rgba(255,255,255,.04);border:1px solid rgba(255,255,255,.06);margin-top:8px;color:#fff;text-decoration:none;font-size:13px}}
.file-row span{{color:var(--sec);font-size:11.5px}}
.ta{{width:100%;border-radius:14px;background:rgba(255,255,255,.05);border:1px solid var(--stroke);color:#fff;padding:11px;font-family:inherit;font-size:14px;outline:none;resize:none}}
.btn-pri{{width:100%;height:44px;border-radius:14px;border:none;background:#fff;color:#0b0b0c;font-size:14px;font-weight:700;margin-top:8px;cursor:pointer}}
.btn-pri:active{{opacity:.85}}
.btn-sub{{width:100%;height:42px;border-radius:14px;border:1px solid var(--stroke);background:rgba(255,255,255,.06);color:#fff;font-size:13.5px;font-weight:600;cursor:pointer}}
.clip-it{{padding:10px 12px;border-radius:12px;background:rgba(255,255,255,.04);border:1px solid rgba(255,255,255,.06);margin-top:7px;font-size:12.5px;word-break:break-word;cursor:pointer}}

/* BOTTOM GLASS NAV DOCK (exact store_04 & web_03!) */
.nav{{flex-shrink:0;display:grid;grid-template-columns:repeat(5,1fr);background:rgba(22,22,26,.88);border:1px solid var(--stroke);border-radius:24px;padding:5px;backdrop-filter:blur(26px)}}
.nb{{border:none;background:transparent;color:var(--sec);border-radius:18px;padding:8px 4px;display:flex;flex-direction:column;align-items:center;gap:4px;font-size:10.5px;font-weight:600;cursor:pointer;position:relative}}
.nb.on{{background:rgba(255,255,255,.10);color:#fff}}
.nb.on::after{{content:'';width:4px;height:4px;border-radius:50%;background:#fff;position:absolute;bottom:3px}}
.toast{{position:fixed;top:60px;left:50%;transform:translateX(-50%) translateY(-12px);opacity:0;background:#fff;color:#0b0b0c;padding:8px 16px;border-radius:999px;font-size:12.5px;font-weight:700;pointer-events:none;transition:all .2s ease;z-index:20}}
.toast.show{{opacity:1;transform:translateX(-50%) translateY(0)}}
</style></head><body>
<div class="bg-glow" id="glow"></div>
<div class="toast" id="toast">Done</div>
<div class="app">
  <div class="topbar">
    <div class="pc-pill"><span class="pc-dot"></span><span>{pc}</span></div>
    <button class="lock-btn" title="Lock & sign out" onclick="logout()">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>
    </button>
  </div>

  <div class="main">
    <!-- 1. NOW TAB -->
    <section class="page" id="p-now">
      <div class="now-wrap">
        <div class="art-box" id="artBox">
          <svg width="56" height="56" viewBox="0 0 24 24" fill="none" stroke="rgba(255,255,255,.35)" stroke-width="1.5"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>
        </div>
        <div class="track">
          <div class="track-t" id="mTitle">Nothing playing</div>
          <div class="track-a" id="mArtist">Play music on your PC</div>
        </div>
        <div class="seek-w">
          <input class="range" id="seek" type="range" min="0" max="1000" value="0">
          <div class="times"><span id="tPos">0:00</span><span id="tDur">0:00</span></div>
        </div>
        <div class="trans">
          <button class="tbtn" onclick="deck('prev')"><svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor"><path d="M6 6h2v12H6zm3.5 6 8.5 6V6z"/></svg></button>
          <button class="tbtn play" id="playBtn" onclick="deck('playpause')"><svg width="26" height="26" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l11-7z"/></svg></button>
          <button class="tbtn" onclick="deck('next')"><svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor"><path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z"/></svg></button>
        </div>
        <div class="vol-row">
          <button class="vol-btn" id="muteBtn" onclick="deck('mute')"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/></svg></button>
          <input class="range" id="vol" type="range" min="0" max="100" value="50">
          <span class="vol-num" id="volNum">50</span>
        </div>
      </div>
    </section>

    <!-- 2. PAD TAB -->
    <section class="page" id="p-pad">
      <div class="pad-wrap">
        <div class="kbd-bar" id="kbdBar">
          <input class="kbd-in" id="kbdIn" placeholder="Type on PC…" autocomplete="off">
          <button class="pbtn kbd" onclick="sendKbd()">Send</button>
          <button class="pbtn kbd" onclick="deck('key/backspace')">⌫</button>
        </div>
        <div id="pad">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M5 3l14 9-6.5 1.5L11 20z"/></svg>
          <span>1 finger move · tap click · 2 fingers scroll</span>
        </div>
        <div class="pad-row">
          <button class="pbtn" onclick="deck('click/left')">Left</button>
          <button class="pbtn" onclick="deck('click/right')">Right</button>
          <button class="pbtn kbd" onclick="toggleKbd()">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="2" y="5" width="20" height="14" rx="3"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M8 15h8"/></svg>
          </button>
        </div>
      </div>
    </section>

    <!-- 3. APPS TAB -->
    <section class="page" id="p-apps">
      <div class="sec-h">Quick Actions</div>
      <div class="grid2" style="margin-bottom:10px">
        <button class="tile" id="tMic" onclick="deck('pc:mic')"><span>Microphone</span><span class="sub" id="tMicS">Toggle mute</span></button>
        <button class="tile" onclick="deck('pc:output')"><span>Audio Output</span><span class="sub">Switch speaker</span></button>
        <button class="tile" onclick="deck('game:shot');toast('Screenshot saved')"><span>Screenshot</span><span class="sub">Save to shelf</span></button>
        <button class="tile" id="tTimer" onclick="deck('pc:timer')"><span>Focus Timer</span><span class="sub" id="tTimerS">Start / Pause</span></button>
      </div>
      <div class="sec-h">Launcher Slots</div>
      <div class="grid2" id="slotsGrid"></div>
    </section>

    <!-- 4. MODES TAB -->
    <section class="page" id="p-modes">
      <div class="seg" id="modeSeg">
        <button class="on" onclick="setMode('slides',this)">Slides</button>
        <button onclick="setMode('movies',this)">Movies</button>
        <button onclick="setMode('keys',this)">Nav Keys</button>
      </div>
      <div id="modeBody"></div>
    </section>

    <!-- 5. PC (FILES, CLIPBOARD & POWER) TAB -->
    <section class="page" id="p-pc">
      <div class="card">
        <div class="sec-h" style="margin-top:0">Send File to PC Shelf</div>
        <input id="fIn" type="file" style="width:100%;color:var(--sec);font-size:13px">
        <button class="btn-pri" onclick="uploadFile()">Upload to PC</button>
        <div id="shelfList"></div>
      </div>
      <div class="card">
        <div class="sec-h" style="margin-top:0">Clipboard Sync</div>
        <textarea class="ta" id="clipIn" rows="2" placeholder="Paste or type text to send to PC clipboard…"></textarea>
        <button class="btn-pri" onclick="sendClip()">Send to PC Clipboard</button>
        <div id="clipList"></div>
      </div>
      <div class="card">
        <div class="sec-h" style="margin-top:0">PC Power & Stream</div>
        <div class="grid3">
          <button class="btn-sub" onclick="deck('obs:rec');toast('OBS Record toggled')">OBS Rec</button>
          <button class="btn-sub" onclick="deck('sys:lock');toast('PC Locked')">Lock PC</button>
          <button class="btn-sub" onclick="if(confirm('Put PC to sleep?'))deck('sys:sleep')">Sleep</button>
        </div>
      </div>
    </section>
  </div>

  <nav class="nav" id="nav">
    <button class="nb" data-t="now"><svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>Now</button>
    <button class="nb" data-t="pad"><svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="4" width="18" height="16" rx="3"/><line x1="3" y1="15" x2="21" y2="15"/></svg>Pad</button>
    <button class="nb" data-t="apps"><svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>Apps</button>
    <button class="nb" data-t="modes"><svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><line x1="4" y1="7" x2="20" y2="7"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="9" cy="7" r="2" fill="currentColor"/><circle cx="15" cy="12" r="2" fill="currentColor"/><circle cx="11" cy="17" r="2" fill="currentColor"/></svg>Modes</button>
    <button class="nb" data-t="pc"><svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="2" y="4" width="20" height="13" rx="2.5"/><path d="M8 21h8M12 17v4"/></svg>PC</button>
  </nav>
</div>
<script>
let lastArtKey='',seeking=false,volDrag=false;
const toastEl=document.getElementById('toast');
function toast(m){{toastEl.textContent=m;toastEl.classList.add('show');clearTimeout(window._tt);window._tt=setTimeout(()=>toastEl.classList.remove('show'),1800);}}
function fmt(s){{s=Math.max(0,Math.floor(s||0));return Math.floor(s/60)+':'+String(s%60).padStart(2,'0');}}
async function deck(p,body){{
  const r=await fetch('/api/deck/'+p,{{method:'POST',headers:{{'X-WinDock-Client':'1'}},body:body||''}});
  if(r.status===401)location.reload();
}}
async function logout(){{await fetch('/api/logout',{{method:'POST',headers:{{'X-WinDock-Client':'1'}}}});location.reload();}}
function go(tab){{
  document.querySelectorAll('.page').forEach(p=>p.classList.toggle('active',p.id==='p-'+tab));
  document.querySelectorAll('.nb').forEach(b=>b.classList.toggle('on',b.dataset.t===tab));
}}
document.getElementById('nav').addEventListener('click',e=>{{const b=e.target.closest('.nb');if(b)go(b.dataset.t);}});
go('{tab}');

function setMode(m,el){{
  document.querySelectorAll('#modeSeg button').forEach(b=>b.classList.toggle('on',b===el));
  const mb=document.getElementById('modeBody');
  if(m==='slides')mb.innerHTML=`<div class="grid2"><button class="tile" style="height:120px" onclick="deck('key/left')"><span>Previous Slide</span><span class="sub">Left Arrow</span></button><button class="tile on" style="height:120px" onclick="deck('key/right')"><span>Next Slide</span><span class="sub">Right Arrow</span></button><button class="tile" onclick="deck('key/f5')"><span>Start Show</span><span class="sub">F5</span></button><button class="tile" onclick="deck('key/esc')"><span>Exit Show</span><span class="sub">Escape</span></button></div>`;
  else if(m==='movies')mb.innerHTML=`<div class="grid2"><button class="tile on" style="grid-column:span 2;height:86px" onclick="deck('key/space')"><span>Play / Pause</span><span class="sub">Spacebar</span></button><button class="tile" onclick="deck('key/left')"><span>Rewind</span><span class="sub">Left Arrow</span></button><button class="tile" onclick="deck('key/right')"><span>Forward</span><span class="sub">Right Arrow</span></button><button class="tile" onclick="deck('key/f11')"><span>Fullscreen</span><span class="sub">F11</span></button><button class="tile" onclick="deck('mute')"><span>Mute Audio</span><span class="sub">Toggle</span></button></div>`;
  else mb.innerHTML=`<div class="grid3" style="margin-bottom:10px"><div></div><button class="pbtn" onclick="deck('key/up')">▲</button><div></div><button class="pbtn" onclick="deck('key/left')">◀</button><button class="pbtn" onclick="deck('key/enter')">OK</button><button class="pbtn" onclick="deck('key/right')">▶</button><div></div><button class="pbtn" onclick="deck('key/down')">▼</button><div></div></div><div class="grid2"><button class="pbtn" onclick="deck('key/esc')">Esc</button><button class="pbtn" onclick="deck('key/space')">Space</button></div>`;
}}
setMode('slides',document.querySelector('#modeSeg button'));

// Precision Trackpad (1-finger move + tap click + 2-finger vertical scroll)
const pad=document.getElementById('pad');
let lx=0,ly=0,mv=0,two=false,sy=0;
pad.addEventListener('touchstart',e=>{{
  if(e.touches.length>=2){{two=true;sy=(e.touches[0].clientY+e.touches[1].clientY)/2;mv=99;}}
  else{{two=false;lx=e.touches[0].clientX;ly=e.touches[0].clientY;mv=0;}}
}},{{passive:false}});
pad.addEventListener('touchmove',e=>{{
  e.preventDefault();
  if(e.touches.length>=2){{
    const cy=(e.touches[0].clientY+e.touches[1].clientY)/2,dy=Math.round((cy-sy)*3.5);
    if(Math.abs(dy)>=12){{sy=cy;deck('scroll?dy='+dy);}}
    return;
  }}
  if(two)return;
  const t=e.touches[0],dx=Math.round((t.clientX-lx)*2.1),dy=Math.round((t.clientY-ly)*2.1);
  lx=t.clientX;ly=t.clientY;mv+=Math.abs(dx)+Math.abs(dy);
  if(dx||dy)deck('move?dx='+dx+'&dy='+dy);
}},{{passive:false}});
pad.addEventListener('touchend',e=>{{if(!two&&mv<7&&e.touches.length===0)deck('click/left');if(e.touches.length===0)two=false;}});

function toggleKbd(){{const b=document.getElementById('kbdBar');b.classList.toggle('open');if(b.classList.contains('open'))document.getElementById('kbdIn').focus();}}
async function sendKbd(){{const i=document.getElementById('kbdIn');if(!i.value)return;await deck('type',i.value);i.value='';toast('Typed on PC');}}
document.getElementById('kbdIn').addEventListener('keydown',e=>{{if(e.key==='Enter'){{e.preventDefault();sendKbd().then(()=>deck('key/enter'));}}}});

const seekEl=document.getElementById('seek'),volEl=document.getElementById('vol');
seekEl.addEventListener('input',()=>seeking=true);
seekEl.addEventListener('change',()=>{{seeking=false;deck('seek?ratio='+(seekEl.value/1000).toFixed(4));}});
volEl.addEventListener('input',()=>{{volDrag=true;document.getElementById('volNum').textContent=volEl.value;}});
volEl.addEventListener('change',()=>{{volDrag=false;deck('vol?v='+volEl.value);}});

async function uploadFile(){{
  const f=document.getElementById('fIn').files[0];if(!f)return toast('Pick a file first');
  toast('Uploading…');
  const r=await fetch('/api/upload?name='+encodeURIComponent(f.name),{{method:'POST',headers:{{'X-WinDock-Client':'1'}},body:f}});
  if(r.status===401)return location.reload();
  toast(r.ok?'Sent to PC shelf!':'Upload failed');poll();
}}
async function sendClip(){{
  const t=document.getElementById('clipIn');if(!t.value.trim())return;
  const r=await fetch('/api/send-text',{{method:'POST',headers:{{'X-WinDock-Client':'1'}},body:t.value}});
  if(r.status===401)return location.reload();
  t.value='';toast('Sent to PC clipboard');poll();
}}

async function poll(){{
  try{{
    const r=await fetch('/api/state',{{cache:'no-store'}});
    if(r.status===401){{location.reload();return;}}
    const s=await r.json();
    document.getElementById('mTitle').textContent=s.media.title||'Nothing playing';
    document.getElementById('mArtist').textContent=s.media.artist||'Play music on your PC';
    document.getElementById('playBtn').innerHTML=s.media.playing
      ?'<svg width="24" height="24" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>'
      :'<svg width="26" height="26" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>';
    document.getElementById('tPos').textContent=fmt(s.media.pos);
    document.getElementById('tDur').textContent=fmt(s.media.dur);
    if(!seeking)seekEl.value=Math.round((s.media.pos/Math.max(1,s.media.dur))*1000);
    if(!volDrag){{volEl.value=Math.round(s.volume);document.getElementById('volNum').textContent=Math.round(s.volume);}}
    const ak=s.media.title+'|'+s.media.has_art;
    if(ak!==lastArtKey){{
      lastArtKey=ak;
      const ab=document.getElementById('artBox');
      ab.innerHTML=s.media.has_art?'<img src="/api/art?t='+Date.now()+'">':'<svg width="56" height="56" viewBox="0 0 24 24" fill="none" stroke="rgba(255,255,255,.35)" stroke-width="1.5"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>';
    }}
    const tm=document.getElementById('tMic');tm.classList.toggle('on',s.mic_muted);document.getElementById('tMicS').textContent=s.mic_muted?'Muted':'Live';
    const tt=document.getElementById('tTimer');tt.classList.toggle('on',s.timer_running);document.getElementById('tTimerS').textContent=fmt(s.timer_secs);
    const rgbClean=/^\d{{1,3}},\d{{1,3}},\d{{1,3}}$/.test(String(s.media.rgb||''))?s.media.rgb:'168,142,245';
    document.getElementById('glow').style.setProperty('--glow','rgba('+rgbClean+',0.32)');
    const sg=document.getElementById('slotsGrid');sg.replaceChildren();
    (s.slots||[]).forEach((n,i)=>{{
      const b=document.createElement('button');b.className='tile';
      b.addEventListener('click',()=>{{deck('slot/'+i);toast('Opened '+String(n));}});
      const sp1=document.createElement('span');sp1.textContent=String(n);
      const sp2=document.createElement('span');sp2.className='sub';sp2.textContent='Slot '+(i+1);
      b.append(sp1,sp2);sg.appendChild(b);
    }});
    const sl=document.getElementById('shelfList');sl.replaceChildren();
    if(s.shelf&&s.shelf.length){{
      s.shelf.forEach((f,i)=>{{
        const a=document.createElement('a');a.className='file-row';a.href='/download/'+i;
        const bn=document.createElement('b');bn.textContent=String(f.name||'file');
        const kb=document.createElement('span');kb.textContent=(Number(f.kb)||0)+' KB';
        a.append(bn,kb);sl.appendChild(a);
      }});
    }}else{{
      const p=document.createElement('p');p.style.cssText='color:var(--sec);font-size:12px;margin:10px 0 0';
      p.textContent='Drop files on the island to download here.';sl.appendChild(p);
    }}
    const cl=document.getElementById('clipList');cl.replaceChildren();
    (s.clips||[]).forEach(c=>{{
      const d=document.createElement('div');d.className='clip-it';d.textContent=String(c);
      d.addEventListener('click',()=>{{navigator.clipboard?.writeText(d.textContent);toast('Copied');}});
      cl.appendChild(d);
    }});
  }}catch(e){{}}
}}
poll();setInterval(poll,1500);
</script></body></html>"##,
        pc = html_esc(pc_name),
        tab = default_tab
    )
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
