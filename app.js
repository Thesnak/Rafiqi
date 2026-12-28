'use strict';
const $ = id => document.getElementById(id);
const all = q => [...document.querySelectorAll(q)];
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const windows = /Windows NT/.test(navigator.userAgent);

/* ---------- Words. Arabic for the page itself is in index.html. ---------- */
const EN = {
  title: 'Rafiqi: a companion on your Windows screen',
  skip: 'Go straight to the download', menu: 'Open the menu',
  n1: 'Start', n2: 'The island', n3: 'Prayer and azkar', n4: 'Rafiqi', n5: 'Download', n6: 'First start', n7: 'About me',
  h1: 'Rafiqi, a companion on your Windows screen',
  lead: 'A small island at the top of the screen with what you need through the day, and a companion who walks below and reminds you of prayers and azkar.',
  get: 'Download Rafiqi for Windows', tour: 'Show me around',
  fine: 'Free, with no account and no tracking. Windows 10 and 11.',
  h2: 'Point at the top and the island opens',
  p2: 'Closed, it is just a small clock. Point at it for music, search, clipboard and more. Try it here.',
  hint: 'Point at the clock, or press it',
  h3: 'Prayers don’t slip by while you work',
  p3: 'A reminder ten minutes before the adhan, one at the adhan, and azkar after each prayer. Morning, evening and bedtime too.',
  city: 'In Settings, open “Prayer times” and press your city. Today’s times are shown right there.',
  p3b: 'Press one and look up:', b1: 'The adhan', b2: 'A dhikr', b3: 'A verse', b4: 'Drink water',
  h4: 'A companion who really moves',
  p4: 'He walks on the desktop, sits down to read and goes home. Pick him up and drop him anywhere, or tell him what to do:',
  m1: 'Wave', m2: 'Read', m3: 'Focus with me', m4: 'Cheer',
  own: 'This is how I look. The app comes with a character of its own, and you can make one that looks like you from a photo.',
  ownlink: 'See the steps with pictures',
  h5: 'Download and install in two minutes', share: 'Copy this page’s link',
  notpc: 'Rafiqi runs on Windows only. Send yourself the link and open it on your PC.',
  q1: 'Why does Windows warn about it?',
  a1: 'The file isn’t signed with a paid certificate. All the code is open on GitHub for you to check. Get it only from here or from GitHub, and if Windows says it found a virus, don’t go on.',
  q2: 'Without installing?', a2: 'Take the portable copy, unzip it into any folder and open rafiqi.exe.', zip: 'Download the portable copy',
  q3: 'Where does my data go?', a3: 'It stays in one folder on your PC. No account, no tracking.', online: 'See everything that goes online',
  h6: 'Once it is running',
  f1: 'Open the island', g1: 'Point at the clock at the top middle of the screen.',
  f2: 'Open Settings', g2: 'Right-click Rafiqi’s icon near the clock. Everything has its own page: Rafiqi, prayer times, verses and azkar, reminders.',
  f3: 'Start a focus session', g3: 'Right-click Rafiqi himself: 25 minutes of work, then a break.',
  h7: 'I’m Mohamed Mahmoud, Abu Obaida',
  p7: 'Big Data Engineer at Fingerprint Consultancy, instructor in AI and data analysis, and MSc student in AI and big data.',
  p7b: 'Rafiqi is free and open source. He reminds you of prayers and helps you focus on your work.',
  l1: 'My website', l2: 'Facebook',
  based: 'Rafiqi is built on', lic: 'under the MIT licence.', code: 'Code on GitHub', bug: 'Report a problem',
  next: 'Go on', hide: 'Hide me', call: 'Call Rafiqi', him: 'Rafiqi: press and he waves',
};
const MORE = {
  ar: {
    sky: { fajr: 'الفجر', dhuhr: 'الظهر', asr: 'العصر', maghrib: 'المغرب', isha: 'العشاء' },
    say: {
      hello: 'أهلًا! أنا رفيقي. تعالى أوريك البرنامج بيعمل إيه، وبعدها أحمّله معاك خطوة بخطوة.',
      show: 'دي الجزيرة. اضغط على أي اسم تحت الصورة وشوف جواها إيه.',
      prayer: 'جرّب «وقت الأذان» وبص على الجزيرة اللي فوق الصفحة.',
      friend: 'دوري أنا! امسكني وارميني، أو اختار حاجة أعملها.',
      download: 'اضغط الزرار الأصفر، وبعدين امشي معايا على الأربع خطوات. الشباك اللي تحت للتجربة بس.',
      first: 'كده خلاص، بقيت جاهز. فاضل أعرّفك بنفسي.',
      about: 'ده أنا في الحقيقة. عجبك رفيقي؟ ابعت الصفحة لحد من صحابك.',
    },
    got: 'التحميل بدأ. هتلاقي الملف في فولدر Downloads باسم Rafiqi-Setup.exe. افتحه وكمّل معايا.',
    notpc: 'إنت مش على ويندوز دلوقتي. ابعت اللينك لنفسك وافتحه من الكمبيوتر.',
    hi: 'وعليكم السلام! نوّرت.', wee: 'هوووب!', read: 'خمس دقايق قراية وأرجعلك.',
    desk: 'يالا نركّز. في البرنامج بعدّلك 25 دقيقة، وبعدها راحة.', celebrate: 'مبروووك!',
    pop: {
      adhan: ['حان الآن موعد أذان المغرب', 'مثال من البرنامج'],
      dhikr: ['سبحان الله وبحمده، سبحان الله العظيم', 'ذكر'],
      verse: ['﴿أَلَا بِذِكْرِ اللَّهِ تَطْمَئِنُّ الْقُلُوبُ﴾', 'سورة الرعد، آية 28'],
      water: ['اشرب شوية مية', 'بيفكّرك كل ما تحب'],
    },
    tabs: {
      music: ['الموسيقى', 'تحكّم في اللي شغّال من أي برنامج، ومعاه الكلمات.'],
      search: ['البحث', 'اكتب أول حروف أي برنامج أو ملف وافتحه.'],
      clipboard: ['الحافظة', 'كل اللي نسخته قبل كده، ترجعله وتلزقه تاني.'],
      calendar: ['التقويم', 'مواعيدك وتذكيراتك في مكان واحد.'],
      notes: ['الملاحظات', 'اكتب فكرتك قبل ما تطير.'],
      shelf: ['الرف', 'حط ملفاتك هنا شوية، واسحبها في المكان اللي عايزه.'],
      tools: ['الأدوات', 'حوّل الصور والملفات وإنت مكانك، والملف الأصلي زي ما هو.'],
      controls: ['التحكم السريع', 'الصوت والإضاءة والواي فاي والبلوتوث.'],
    },
    steps: ['افتح الملف', 'عدّي التحذير', 'اضغط Install', 'قول Yes'],
    file: 'افتح الملف من فولدر Downloads، أو من سهم التحميلات في المتصفح.', open: 'افتح الملف',
    warnA: 'ويندوز ممكن يوريك الشباك ده. اضغط «More info» الأول.', warnB: 'دلوقتي ظهر «Run anyway». اضغطه.',
    inst: 'سيب الفولدر زي ما هو، أو اختار غيره، واضغط Install.',
    yes: 'ويندوز هيسألك مرة واحدة. قول Yes لو عايز الإشعارات تظهر في الجزيرة. لو قلت No، كل الباقي هيشتغل عادي.',
    ask: 'تسمح للتطبيق ده يعمل تغييرات؟', setup: 'تسطيب رفيقي',
    done: 'خلصنا! رفيقي هيشتغل لوحده، وهيفتح مع الجهاز كل مرة.', again: 'عيد الخطوات',
    copied: 'اللينك اتنسخ',
  },
  en: {
    sky: { fajr: 'Fajr', dhuhr: 'Dhuhr', asr: 'Asr', maghrib: 'Maghrib', isha: 'Isha' },
    say: {
      hello: 'Hello! I’m Rafiqi. Let me show you what the app does, then we’ll download it together.',
      show: 'This is the island. Press any name below the picture to see inside.',
      prayer: 'Try “The adhan” and watch the island at the top of the page.',
      friend: 'My turn! Pick me up and drop me, or choose something for me to do.',
      download: 'Press the yellow button, then follow the four steps with me. The window below is only for practice.',
      first: 'You’re all set. Now let me introduce myself.',
      about: 'This is me in real life. Like Rafiqi? Send this page to a friend.',
    },
    got: 'The download has started. The file is Rafiqi-Setup.exe in your Downloads folder. Open it and go on with me.',
    notpc: 'You’re not on Windows right now. Send yourself the link and open it on your PC.',
    hi: 'Peace be upon you! Good to see you.', wee: 'Whee!', read: 'Five minutes of reading and I’m back.',
    desk: 'Let’s focus. In the app I count 25 minutes for you, then a break.', celebrate: 'Hooray!',
    pop: {
      adhan: ['It is time for the Maghrib adhan', 'An example from the app'],
      dhikr: ['سبحان الله وبحمده، سبحان الله العظيم', 'A dhikr'],
      verse: ['﴿أَلَا بِذِكْرِ اللَّهِ تَطْمَئِنُّ الْقُلُوبُ﴾', 'Ar-Ra‘d, verse 28'],
      water: ['Have some water', 'As often as you like'],
    },
    tabs: {
      music: ['Music', 'Control what any app is playing, with the lyrics.'],
      search: ['Search', 'Type the first letters of an app or file and open it.'],
      clipboard: ['Clipboard', 'Everything you copied, ready to paste again.'],
      calendar: ['Calendar', 'Your events and reminders in one place.'],
      notes: ['Notes', 'Write the thought down before it’s gone.'],
      shelf: ['Shelf', 'Put files here for a while, then drag them where you need them.'],
      tools: ['Tools', 'Convert pictures and files on the spot. The original stays as it is.'],
      controls: ['Quick Controls', 'Volume, brightness, Wi-Fi and Bluetooth.'],
    },
    steps: ['Open the file', 'Pass the warning', 'Press Install', 'Say Yes'],
    file: 'Open the file from your Downloads folder, or from the browser’s downloads.', open: 'Open the file',
    warnA: 'Windows may show you this window. Press “More info” first.', warnB: '“Run anyway” has appeared. Press it.',
    inst: 'Leave the folder as it is, or choose another, and press Install.',
    yes: 'Windows asks once. Say Yes if you want notifications in the island. With No, everything else still works.',
    ask: 'Do you want to allow this app to make changes?', setup: 'Rafiqi setup',
    done: 'Done! Rafiqi starts by himself, and again each time you sign in.', again: 'Go through it again',
    copied: 'Link copied',
  },
};
const AR = { title: document.title };
all('[data-t]').forEach(e => { AR[e.dataset.t] = e.textContent; });
all('[data-ta]').forEach(e => { AR[e.dataset.ta] = e.getAttribute('aria-label'); });
let lang = 'ar';
let w = MORE.ar;
const store = { get: k => { try { return localStorage.getItem(k); } catch { return null; } }, set: (k, v) => { try { localStorage.setItem(k, v); } catch { /* private window */ } } };

function speak(to) {
  lang = to; w = MORE[to];
  const words = to === 'en' ? EN : AR;
  document.documentElement.lang = to;
  document.documentElement.dir = to === 'en' ? 'ltr' : 'rtl';
  document.title = words.title;
  all('[data-t]').forEach(e => { e.textContent = words[e.dataset.t]; });
  all('[data-ta]').forEach(e => e.setAttribute('aria-label', words[e.dataset.ta]));
  $('lang').textContent = to === 'en' ? 'العربية' : 'English';
  $('lang').lang = to === 'en' ? 'ar' : 'en';
  $('ownlink').href = 'https://github.com/Thesnak/Rafiqi/blob/main/docs/own-look' + (to === 'en' ? '' : '.ar') + '.md';
  $('city').src = `img/city-${to}.webp`;
  store.set('lang', to);
  drawTabs(); drawSteps(); drawPlay();
  if (here) arrive(here, true);
}

/* ---------- Rafiqi himself ---------- */
// Name: frames, width and height of one, frames a second.
const LOOKS = { walk: [8, 210, 343, 11], wave: [8, 142, 340, 8], talk: [8, 136, 340, 4], celebrate: [8, 160, 377, 9], read: [4, 128, 190, 1.4], desk: [4, 190, 254, 4] };
Object.keys(LOOKS).forEach(n => { new Image().src = `img/${n}.webp`; });
const him = $('him'), figure = $('figure'), say = $('say');
const me = { x: -160, lift: 0, fall: 0, goal: null, look: 'walk', since: 0, until: 0, left: false, held: false, hidden: store.get('hidden') === '1' };

let tall = 200, ground = 60;
function measure() {
  const probe = document.createElement('i');
  probe.style.cssText = 'position:absolute;visibility:hidden;width:var(--ground);height:var(--him)';
  document.body.append(probe);
  tall = probe.offsetHeight; ground = probe.offsetWidth; probe.remove();
}
function look(name, ms) { me.look = name; me.since = performance.now(); me.until = ms ? me.since + ms : 0; wake(); }
function tell(text) { $('line').textContent = text; }
function goTo(x) { if (calm) { me.x = x; me.goal = null; look('talk', 1); } else { me.goal = x; look('walk'); } }

function draw(now) {
  const [n, fw, fh, fps] = LOOKS[me.look];
  // 340 px in the sheets is a man standing; the desk and book are to the same scale.
  const s = tall / 340;
  const still = calm || (me.look === 'talk' && !me.until);

  let f = still ? (me.look === 'celebrate' ? 4 : 0) : Math.floor((now - me.since) / 1000 * fps);
  f %= n;
  figure.style.cssText = `width:${fw * s}px;height:${fh * s}px;background-image:url(img/${me.look}.webp);background-size:${n * fw * s}px ${fh * s}px;background-position:${-f * fw * s}px 0;transform:scaleX(${me.left && me.look === 'walk' ? -1 : 1})`;
  const wide = innerWidth, high = innerHeight;
  const x = me.x - fw * s / 2, y = high - ground * .55 - fh * s - me.lift;
  him.style.transform = `translate(${x}px,${y}px)`;
  // The words stand beside him, on the side with more room.
  const bw = say.offsetWidth, bh = say.offsetHeight, gap = tall * .3;
  const right = me.x < wide / 2;
  let bx = right ? me.x + gap : me.x - gap - bw;
  bx = Math.max(10, Math.min(wide - bw - 10, bx));
  const by = Math.max(60, Math.min(high - bh - 12, high - ground * .55 - tall - me.lift + (wide > 760 ? -bh * .35 : 0)));
  say.style.transform = `translate(${bx}px,${by}px)`;
}

let running = 0, last = 0;
function wake() { if (!running) { last = performance.now(); running = requestAnimationFrame(step); } }
function step(now) {
  const dt = Math.min(.05, (now - last) / 1000); last = now; running = 0;
  if (!me.held && me.lift > 0) {
    me.fall += 2600 * dt; me.lift = Math.max(0, me.lift - me.fall * dt);
    if (!me.lift) { me.fall = 0; look('talk', 1200); }
  }
  if (me.goal !== null && !me.held && !me.lift) {
    const far = me.goal - me.x, pace = Math.max(tall * 1.25, Math.abs(far) * 1.1) * dt;
    me.left = far < 0;
    if (Math.abs(far) <= pace) { me.x = me.goal; me.goal = null; look('talk', 2600); } else me.x += Math.sign(far) * pace;
  }
  if (me.until && now > me.until) look('talk');
  draw(now);
  const busy = me.held || me.lift || me.goal !== null || me.until || me.look === 'read' || me.look === 'desk';
  if (busy && !me.hidden) running = requestAnimationFrame(step);
}

const spot = side => {
  const start = document.documentElement.dir === 'rtl' ? 'right' : 'left';
  if (innerWidth <= 760) return 52;
  // The text is on one side of the page, he stands on the other.
  const onLeft = (side === 'end') === (start === 'right');
  return onLeft ? Math.max(130, innerWidth * .13) : innerWidth - Math.max(130, innerWidth * .13);
};

/* ---------- Sections and sky ---------- */
const parts = all('section');
let here = null;
function arrive(part, again) {
  if (part !== here) openMenu(false);
  here = part;
  document.body.dataset.sky = part.dataset.sky;
  document.body.dataset.part = part.id;
  $('skyname').textContent = w.sky[part.dataset.sky];
  tell(part.id === 'download' && !windows ? w.notpc : w.say[part.id]);
  $('next').hidden = part === parts.at(-1);
  if (!me.held) { const x = spot(part.dataset.side); if (Math.abs(x - me.x) > 4) goTo(x); else look('talk', again ? 1 : 2600); }
}
const middle = new IntersectionObserver(list => list.forEach(e => { if (e.isIntersecting && e.target !== here) arrive(e.target); }), { rootMargin: '-50% 0px -50% 0px' });
all('[data-next]').forEach(b => b.addEventListener('click', () => {
  const next = parts[Math.min(parts.length - 1, parts.indexOf(here) + 1)];
  next.scrollIntoView();
}));

/* ---------- Picking him up ---------- */
let grab = null;
him.addEventListener('pointerdown', e => { grab = { x: e.clientX, y: e.clientY, lift: me.lift, hx: me.x, moved: false }; him.setPointerCapture(e.pointerId); });
him.addEventListener('pointermove', e => {
  if (!grab) return;
  const dx = e.clientX - grab.x, dy = e.clientY - grab.y;
  if (!grab.moved && Math.hypot(dx, dy) < 6) return;
  if (!grab.moved) { grab.moved = true; me.held = true; me.goal = null; look('celebrate'); tell(w.wee); }
  me.x = Math.max(30, Math.min(innerWidth - 30, grab.hx + dx)); me.lift = Math.max(0, grab.lift - dy); wake();
});
const drop = () => { if (grab?.moved) { me.held = false; me.fall = 0; if (!me.lift) look('talk', 800); wake(); him.dataset.dropped = '1'; } grab = null; };
him.addEventListener('pointerup', drop); him.addEventListener('pointercancel', drop);
him.addEventListener('click', () => { if (him.dataset.dropped) { delete him.dataset.dropped; return; } act('wave'); });

function act(move) {
  me.goal = null; appear();
  if (move === 'wave') { look('wave', 2400); tell(w.hi); }
  if (move === 'celebrate') { look('celebrate', 1780); tell(w.celebrate); }
  if (move === 'read') { look('read', 9000); tell(w.read); }
  if (move === 'desk') { look('desk', 9000); tell(w.desk); }
}
all('[data-move]').forEach(b => b.addEventListener('click', () => act(b.dataset.move)));

function appear() { me.hidden = false; $('guide').hidden = false; $('call').hidden = true; store.set('hidden', '0'); wake(); }
$('hide').addEventListener('click', () => { me.hidden = true; $('guide').hidden = true; $('call').hidden = false; store.set('hidden', '1'); $('call').focus(); });
$('call').addEventListener('click', () => { appear(); act('wave'); him.focus(); });

/* ---------- The page's island ---------- */
const island = $('island'), pill = $('pill'), menu = $('menu'), popup = $('popup');
let popTimer = 0;
const openMenu = on => { menu.hidden = !on; pill.setAttribute('aria-expanded', on); if (on) popup.hidden = true; };
pill.addEventListener('click', () => openMenu(menu.hidden));
menu.addEventListener('click', e => { if (e.target.closest('a')) openMenu(false); });
document.addEventListener('pointerdown', e => { if (!island.contains(e.target)) openMenu(false); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !menu.hidden) { openMenu(false); pill.focus(); } });
$('lang').addEventListener('click', () => { speak(lang === 'ar' ? 'en' : 'ar'); openMenu(false); });
all('[data-pop]').forEach(b => b.addEventListener('click', () => {
  const kind = b.dataset.pop;
  openMenu(false); popup.hidden = true; void popup.offsetWidth;
  [$('poptext').textContent, $('popsub').textContent] = w.pop[kind];
  popup.hidden = false; clearTimeout(popTimer); popTimer = setTimeout(() => { popup.hidden = true; }, 6000);
  if (!me.hidden) look({ adhan: 'wave', dhikr: 'read', verse: 'read', water: 'talk' }[kind], 5000);
}));
function clock() {
  const t = new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
  $('clock').textContent = t; $('notchclock').textContent = t;
}
clock(); setInterval(clock, 10000);

/* ---------- Trying the island ---------- */
const desk = $('desk'), shot = $('shot');
let tab = 'music';
const show = (name, on) => { tab = name; shot.src = `img/${name}.webp`; shot.alt = w.tabs[name][0]; $('cap').textContent = w.tabs[name][1]; if (on) desk.classList.add('on'); all('#tabs button').forEach(b => b.setAttribute('aria-pressed', b.dataset.tab === name)); };
function drawTabs() {
  $('tabs').replaceChildren(...Object.entries(w.tabs).map(([k, v]) => {
    const b = document.createElement('button'); b.textContent = v[0]; b.dataset.tab = k;
    b.addEventListener('click', () => show(k, true)); return b;
  }));
  show(tab);
}
$('notch').addEventListener('pointerenter', () => desk.classList.add('on'));
desk.addEventListener('click', () => desk.classList.toggle('on', !desk.classList.contains('on')));
desk.addEventListener('pointerleave', e => { if (e.pointerType === 'mouse') desk.classList.remove('on'); });

/* ---------- Installing, step by step ---------- */
let at = 0, info = false;
const el = (tag, cls, text, click) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; if (click) e.addEventListener('click', click); return e; };
function goStep(n) { at = n; info = false; drawSteps(); drawPlay(); $('play').querySelector('.hot')?.focus({ preventScroll: true }); if (innerWidth <= 760) $('steps').scrollIntoView(); }
function drawSteps() {
  $('steps').replaceChildren(...w.steps.map((s, i) => {
    const li = el('li'), b = el('button', '', '', () => goStep(i));
    b.setAttribute('aria-pressed', i === at); b.append(el('b', '', String(i + 1)), s); li.append(b); return li;
  }));
}
function drawPlay() {
  const p = $('play'), win = el('div', 'win');
  win.dir = 'ltr';
  if (at === 0) { win.append(el('strong', '', 'Rafiqi-Setup.exe'), el('button', 'hot', w.open, () => goStep(1))); p.replaceChildren(el('p', '', w.file), win); }
  if (at === 1) {
    win.classList.add('blue'); win.append(el('strong', '', 'Windows protected your PC'));
    if (info) win.append(el('div', '', 'App: Rafiqi-Setup.exe'), el('button', 'hot', 'Run anyway', () => goStep(2)), el('button', '', 'Don’t run'));
    else win.append(el('button', 'link hot', 'More info', () => { info = true; drawPlay(); $('play').querySelector('.hot').focus({ preventScroll: true }); }));
    p.replaceChildren(el('p', '', info ? w.warnB : w.warnA), win);
  }
  if (at === 2) { win.append(el('strong', '', w.setup), el('button', 'hot', 'Install', () => goStep(3))); p.replaceChildren(el('p', '', w.inst), win); }
  if (at === 3) { win.append(el('strong', '', w.ask), el('button', 'hot', 'Yes', finish), el('button', '', 'No', finish)); p.replaceChildren(el('p', '', w.yes), win); }
  if (at === 4) { p.replaceChildren(el('p', '', w.done), el('p')); p.lastChild.append(el('button', '', w.again, () => goStep(0))); }
}
function finish() { at = 4; drawSteps(); drawPlay(); if (!me.hidden) { act('celebrate'); tell(w.done); } }

all('[data-get]').forEach(a => a.addEventListener('click', e => {
  if (!windows) { e.preventDefault(); $('notpc').hidden = false; $('download').scrollIntoView(); tell(w.notpc); return; }
  goStep(0); $('download').scrollIntoView();
  setTimeout(() => { if (!me.hidden) { look('celebrate', 1780); tell(w.got); } }, calm ? 0 : 900);
}));
$('notpc').hidden = windows;
$('share').addEventListener('click', async () => {
  const url = 'https://thesnak.github.io/Rafiqi/';
  try {
    if (!windows && navigator.share) { await navigator.share({ title: document.title, url }); return; }
    await navigator.clipboard.writeText(url); $('share').textContent = w.copied;
    setTimeout(() => { $('share').textContent = lang === 'en' ? EN.share : AR.share; }, 2500);
  } catch { /* closed without sharing */ }
});

/* ---------- Start ---------- */
measure();
addEventListener('resize', () => { measure(); if (here && !me.held) { me.x = spot(here.dataset.side); me.goal = null; } wake(); });
if (me.hidden) { $('guide').hidden = true; $('call').hidden = false; }
const wanted = new URLSearchParams(location.search).get('lang') || store.get('lang');
if (wanted === 'en') speak('en'); else { drawTabs(); drawSteps(); drawPlay(); }
parts.forEach(p => middle.observe(p));
document.fonts?.ready.then(wake);
