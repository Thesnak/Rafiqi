'use strict';
const $ = id => document.getElementById(id);
const all = q => [...document.querySelectorAll(q)];
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const windows = /Windows NT/.test(navigator.userAgent);

/* ---------- Words. Arabic for the page itself is in index.html. ---------- */
const EN = {
  title: 'Rafiqi: a companion on your Windows screen',
  skip: 'Go straight to the download', menu: 'Open the menu',
  n1: 'Start', n2: 'The island', n3: 'Prayer and azkar', n4: 'Rafiqi', n5: 'Download', n6: 'First start', n7: 'About me', n8: 'The dock', n9: 'Converting files', n10: 'Voice commands', n11: 'The film',
  h1: 'Rafiqi, a companion on your Windows screen',
  lead: 'A small island at the top of the screen with what you need through the day, and a companion who walks below and reminds you of prayers and azkar.',
  get: 'Download Rafiqi for Windows', tour: 'Show me around',
  fine: 'Free, with no account and no tracking. Windows 10 and 11.',
  h11: 'Rafiqi in half a minute', film: 'A short film about Rafiqi',
  p11: 'Play it to see the whole app at once. The film is in Egyptian Arabic, with the words on screen.',
  h2: 'Point at the top and the island opens',
  p2: 'Closed, it is just a small clock. Point at it for music, search, clipboard and more. Try it here.',
  hint: 'Point at the clock, or press it',
  h3: 'Prayers don’t slip by while you work',
  p3: 'A reminder ten minutes before the adhan, one at the adhan, and azkar after each prayer. Morning, evening and bedtime too.',
  h8: 'A dock instead of the taskbar',
  p8: 'Your open and pinned apps, unread counts on each, battery and clock. Put it at the bottom, top or side. Choose what it shows:',
  d1: 'Next prayer', d2: 'Processor and memory', d3: 'Timer', d4: 'Put it on top',
  d5: 'It starts switched off. Turn it on in Settings, Taskbar, and go back to Windows’ taskbar any time with a right-click.',
  h9: 'Drag a file and convert it right there',
  p9: 'Hold Ctrl and drag any file: a wheel opens at the pointer. Drop the file on the format you want. Try it here: drag a file, or press it.',
  w1: 'Pictures, sound, video, PDF, Word, Excel and PowerPoint, all on your PC. Office files need Microsoft Office or LibreOffice. Switch the wheel on in Settings, Tabs.',
  h10: 'Say it, and it’s done',
  p10: 'Press Ctrl+Alt+Space and speak Arabic or English. Your voice is understood on your PC and sent to nobody. Pick a sentence and look up:',
  v1: 'You can make commands in your own words: one sentence that opens a site, an app or several things. They start switched off, and the speech file is downloaded once from their page in Settings, where you also choose English. Rafiqi answers in the language you use him in.',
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
      film: 'ده أنا في الفيديو، بس بالبدلة الخضرا. دوس تشغيل واتفرج.',
      show: 'دي الجزيرة. اضغط على أي اسم تحت الصورة وشوف جواها إيه.',
      dock: 'مرّر الماوس على البرامج وشوفها بتكبر. وضيف عليه اللي يهمك.',
      files: 'أهم حاجة عندي: امسك photo.png واسحبه. ولو عايز الأدوات، دوس Tab.',
      voice: 'اضغط «علّي الصوت» وبص على الجزيرة فوق.',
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
    apps: ['ابدأ', 'البحث', 'الملفات', 'المتصفح', 'البريد', 'الموسيقى', 'الصور', 'الملاحظات', 'الطرفية', 'الألعاب'],
    maghrib: 'المغرب', turn: 'اقلبها للأدوات', back: 'ارجع للصيغ', shut: 'اقفل العجلة',
    ring: { half: 'نصف الأبعاد', small: 'ملف أصغر', gray: 'أبيض وأسود', clean: 'بلا بيانات', crop: 'قص ومقاس', zip: 'ZIP', text: 'النص', pages: 'اختر صفحات', split: 'كل صفحة لوحدها', gif: 'GIF' },
    made: n => `اتعمل ${n} جنب الأصلي، والأصلي زي ما هو.`, crop: 'في البرنامج الصورة بتتفتح في الجزيرة، وتقص وتختار المقاس.', pagesask: 'في البرنامج بيسألك: صفحات إيه؟ مثلًا 1-3 و 5.', split: 'كل صفحة بقت ملف PDF لوحدها، والأصلي زي ما هو.',
    listen: 'سامعك...', sub: 'اتكلم',
    says: [['علّي الصوت', 'الصوت 60%'], ['الصلاة الجاية امتى؟', 'المغرب بعد 40 دقيقة'], ['فكّرني بعد ربع ساعة', 'هفكّرك بعد 15 دقيقة'], ['وقّف الأذان', 'وقّفت الأذان'], ['افتح يوتيوب', 'بفتح'], ['اقفل الشاشة', 'قفل الشاشة']],
  },
  en: {
    sky: { fajr: 'Fajr', dhuhr: 'Dhuhr', asr: 'Asr', maghrib: 'Maghrib', isha: 'Isha' },
    say: {
      hello: 'Hello! I’m Rafiqi. Let me show you what the app does, then we’ll download it together.',
      film: 'That’s the app’s own Rafiqi, in the green suit. Press play and watch.',
      show: 'This is the island. Press any name below the picture to see inside.',
      dock: 'Move over the apps and watch them grow. Add what matters to you.',
      files: 'My favourite: grab photo.png and drag it. For the tools, press Tab.',
      voice: 'Press “Volume up” and watch the island at the top.',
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
    apps: ['Start', 'Search', 'Files', 'Browser', 'Mail', 'Music', 'Photos', 'Notes', 'Terminal', 'Games'],
    maghrib: 'Maghrib', turn: 'Turn it to the tools', back: 'Back to the formats', shut: 'Close the wheel',
    ring: { half: 'Half size', small: 'Smaller file', gray: 'Black & white', clean: 'No details', crop: 'Crop & size', zip: 'ZIP', text: 'Text', pages: 'Choose pages', split: 'Page by page', gif: 'GIF' },
    made: n => `${n} was made next to the original, which stays as it is.`, crop: 'In the app the picture opens in the island, to crop it and choose its size.', pagesask: 'The app asks which pages, for example 1-3, 5.', split: 'Each page is now a PDF of its own. The original stays as it is.',
    listen: 'Listening...', sub: 'Speak',
    says: [['Volume up', 'Volume 60%'], ['Next prayer', 'Maghrib at 17:00, 40 min left'], ['Remind me in 10 minutes', 'I’ll remind you in 10 min'], ['Stop the adhan', 'The adhan is stopped'], ['Open YouTube', 'Opening…'], ['Lock screen', 'Lock the screen']],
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
  drawTabs(); drawSteps(); drawPlay(); drawDock(); drawSays(); shut(); drawChips();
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
  if (part.id !== 'film') $('movie').pause();
  document.body.dataset.sky = part.dataset.sky;
  document.body.dataset.side = part.dataset.side;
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
function pop(words) {
  openMenu(false); popup.hidden = true; void popup.offsetWidth;
  [$('poptext').textContent, $('popsub').textContent] = words;
  popup.hidden = false; clearTimeout(popTimer); popTimer = setTimeout(() => { popup.hidden = true; }, 6000);
}
all('[data-pop]').forEach(b => b.addEventListener('click', () => {
  const kind = b.dataset.pop;
  clearTimeout(answer); pop(w.pop[kind]);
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

/* ---------- The dock ---------- */
const bar = $('dockbar'), extras = new Set(['prayer']);
let front = 3;
const opened = new Set([2, 3, 4, 5, 8]);
function drawDock() {
  const line = (a, b, cls) => { const s = document.createElement('span'); if (cls) s.className = cls; s.append(a, document.createElement('br'), b); return s; };
  const items = w.apps.map((name, i) => {
    const b = document.createElement('button'), pic = document.createElement('i');
    b.title = name; b.setAttribute('aria-label', name); pic.style.backgroundPosition = `${i / 9 * 100}% 0`; b.append(pic);
    if (i > 5) b.classList.add('more');
    if (opened.has(i)) b.classList.add('open');
    if (i === front) b.classList.add('now');
    b.addEventListener('click', () => { if (i < 2) return; opened.add(i); front = i; drawDock(); bar.children[i].focus({ preventScroll: true }); });
    return b;
  });
  items.push(document.createElement('hr'));
  if (extras.has('timer')) items.push(line('⏱', '25:00'));
  if (extras.has('prayer')) items.push(line(w.maghrib, '0:40'));
  if (extras.has('cpu')) items.push(line('CPU 12%', 'RAM 48%'));
  items.push(line('84%', '🔋', 'more'), line($('clock').textContent, new Date().toLocaleDateString('en-GB')));
  bar.replaceChildren(...items);
}
const swell = x => all('#dockbar button').forEach(b => {
  const r = b.getBoundingClientRect(), far = x === null ? 1 : Math.min(1, Math.abs(x - r.left - r.width / 2) / 95);
  b.firstChild.style.transform = `scale(${1 + .6 * (1 - far) ** 1.4})`;
});
bar.addEventListener('pointermove', e => { if (e.pointerType === 'mouse' && !calm) swell(e.clientX); });
bar.addEventListener('pointerleave', () => swell(null));
all('[data-extra]').forEach(b => b.addEventListener('click', () => {
  const k = b.dataset.extra; if (!extras.delete(k)) extras.add(k);
  b.setAttribute('aria-pressed', extras.has(k)); drawDock();
}));
$('ontop').addEventListener('click', () => $('ontop').setAttribute('aria-pressed', bar.classList.toggle('top')));

/* ---------- The wheel ---------- */
// What the app's own ring offers for each kind: formats, then tools.
const FILES = {
  'photo.png': [['JPG', 'PDF', 'TIFF', 'BMP'], ['half', 'small', 'gray', 'clean', 'crop', 'zip']],
  'report.pdf': [['Word', 'text', 'JPG', 'PNG'], ['split', 'pages', 'zip']],
  'film.mp4': [['MP4 720p', 'MP3', 'WAV'], ['gif', 'zip']],
};
const ENDING = { Word: 'docx', text: 'txt', gif: 'gif', zip: 'zip', JPG: 'jpg', PNG: 'png', PDF: 'pdf', TIFF: 'tiff', BMP: 'bmp', MP3: 'mp3', WAV: 'wav' };
const box = $('wheelbox'), ring = $('ring'), chips = $('chips');
const R = 132;
let file = null, face = 0, made = '', pull = null;
function drawChips() {
  chips.replaceChildren(...Object.keys(FILES).map(name => {
    const b = document.createElement('button'); b.textContent = name; b.dataset.file = name;
    b.addEventListener('pointerdown', e => { b.setPointerCapture(e.pointerId); pull = { b, x: e.clientX, y: e.clientY, moved: false }; });
    b.addEventListener('pointermove', e => {
      if (pull?.b !== b) return;
      const dx = e.clientX - pull.x, dy = e.clientY - pull.y;
      if (!pull.moved && Math.hypot(dx, dy) < 8) return;
      if (!pull.moved) { pull.moved = true; b.classList.add('up'); ring.classList.add('pulled'); open(name, e.clientX, e.clientY); }
      b.style.transform = `translate(${dx}px,${dy + 30}px) scale(.8)`; aim(e.clientX, e.clientY);
    });
    const end = e => {
      if (pull?.b !== b) return;
      const moved = pull.moved, on = ring.querySelector('.on'); pull = null; ring.classList.remove('pulled');
      if (!moved) return;
      b.dataset.moved = '1'; setTimeout(() => delete b.dataset.moved);
      b.classList.remove('up'); b.style.transform = '';
      if (on && e.type === 'pointerup') choose(on.dataset.to); else shut();
    };
    b.addEventListener('pointerup', end); b.addEventListener('pointercancel', end);
    b.addEventListener('click', () => { if (b.dataset.moved) return; open(name); ring.querySelector('g').focus({ preventScroll: true }); });
    return b;
  }));
  if (made) { const s = document.createElement('span'); s.textContent = made; chips.append(s); }
}
function open(name, x, y) {
  file = name; face = 0; made = ''; $('made').textContent = '';
  chips.querySelector('span')?.remove();
  const r = box.getBoundingClientRect(), wide = box.clientWidth, high = box.clientHeight;
  const cx = x === undefined ? wide / 2 : x - r.left, cy = y === undefined ? R + 6 : y - r.top;
  ring.style.left = `${Math.max(R + 4, Math.min(wide - R - 4, cx)) - R}px`;
  ring.style.top = `${Math.max(R + 4, Math.min(high - R - 62, cy)) - R}px`;
  ring.hidden = false; drawRing();
}
function shut() { ring.hidden = true; file = null; }
const SVG = (tag, at) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); Object.entries(at).forEach(([k, v]) => e.setAttribute(k, v)); return e; };
function drawRing() {
  const list = FILES[file][face], n = list.length, svg = SVG('svg', { viewBox: '-132 -132 264 264' });
  svg.append(SVG('circle', { r: 131, fill: '#17171aeb', stroke: '#ffffff40' }));
  const at = (a, d) => `${(Math.sin(a) * d).toFixed(1)} ${(-Math.cos(a) * d).toFixed(1)}`;
  list.forEach((to, i) => {
    const mid = i / n * 2 * Math.PI, half = Math.PI / n, a = mid - half + .03, b = mid + half - .03, a2 = mid - half + .07, b2 = mid + half - .07, big = 2 * half > Math.PI ? 1 : 0;
    const g = SVG('g', { role: 'button', tabindex: 0, 'data-to': to, 'aria-label': w.ring[to] || to });
    g.append(SVG('path', { d: `M${at(a, 125)}A125 125 0 ${big} 1 ${at(b, 125)}L${at(b2, 46)}A46 46 0 ${big} 0 ${at(a2, 46)}Z` }));
    const words = (w.ring[to] || to).split(n > 4 ? ' ' : '\n');
    words.forEach((word, j) => { const t = SVG('text', { x: Math.sin(mid) * 87, y: -Math.cos(mid) * 87 + 5 + (j - (words.length - 1) / 2) * 17 }); t.textContent = word; g.append(t); });
    g.addEventListener('click', () => choose(to));
    g.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); choose(to); } });
    svg.append(g);
  });
  const hub = SVG('g', { role: 'button', tabindex: 0, 'aria-label': face ? w.back : w.turn });
  hub.append(SVG('path', { d: 'M0-37A37 37 0 1 1-.1-37Z' }));
  const tab = SVG('text', { y: 1 }); tab.textContent = 'Tab';
  hub.append(tab, SVG('circle', { cx: -5, cy: 15, r: 2.5, fill: face ? '#888' : '#fff' }), SVG('circle', { cx: 5, cy: 15, r: 2.5, fill: face ? '#fff' : '#888' }));
  hub.addEventListener('click', turn);
  hub.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); turn(); ring.querySelector('g').focus({ preventScroll: true }); } });
  svg.append(hub); ring.replaceChildren(svg);
}
function turn() { face = 1 - face; drawRing(); if (pull?.moved) aim(pull.lx, pull.ly); }
function aim(x, y) {
  pull.lx = x; pull.ly = y;
  const r = ring.getBoundingClientRect(), dx = x - r.left - R, dy = y - r.top - R, far = Math.hypot(dx, dy), list = [...ring.querySelectorAll('[data-to]')];
  const i = Math.round(Math.atan2(dx, -dy) / (2 * Math.PI) * list.length + list.length) % list.length;
  list.forEach((g, j) => g.classList.toggle('on', j === i && far > 42 && far < R));
}
function choose(to) {
  const stem = file.split('.')[0], from = file.split('.')[1];
  let words;
  if (to === 'crop') words = w.crop;
  else if (to === 'pages') words = w.pagesask;
  else if (to === 'split') words = w.split;
  else { const end = ENDING[to] || from; made = `${stem}${end === from ? ' (2)' : ''}.${end}`; words = w.made(`\u2066${made}\u2069`); }
  const name = file; shut(); drawChips(); $('made').textContent = words;
  chips.querySelector(`[data-file="${name}"]`).focus({ preventScroll: true });
  if (!me.hidden) look('celebrate', 1780);
}
document.addEventListener('keydown', e => {
  if (ring.hidden) return;
  if (e.key === 'Tab' && pull?.moved) { e.preventDefault(); turn(); }
  if (e.key === 'Escape') { const name = file; shut(); if (!pull) chips.querySelector(`[data-file="${name}"]`).focus({ preventScroll: true }); }
});
box.addEventListener('pointerdown', e => { if (e.target === box || e.target === chips) shut(); });

/* ---------- Spoken commands ---------- */
let answer = 0;
function drawSays() {
  $('says').replaceChildren(...w.says.map(([heard, said]) => {
    const b = document.createElement('button'); b.textContent = `«${heard}»`;
    if (lang === 'en') b.textContent = `“${heard}”`;
    b.addEventListener('click', () => { clearTimeout(answer); pop([w.listen, w.sub]); if (!me.hidden) look('talk', 3000); answer = setTimeout(() => pop([heard, said]), 1100); });
    return b;
  }));
}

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
if (wanted === 'en') speak('en'); else { drawTabs(); drawSteps(); drawPlay(); drawDock(); drawSays(); drawChips(); }
parts.forEach(p => middle.observe(p));
document.fonts?.ready.then(wake);
