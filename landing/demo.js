const $ = selector => document.querySelector(selector);
const library = [
  { title: 'Midnight Drive', artist: 'Neon Coast', duration: '3:42', position: 'left top' },
  { title: 'Ocean Eyes (Live)', artist: 'Pacific Sessions', duration: '5:18', position: 'right top' },
  { title: 'Lunar Bloom', artist: 'Violet Sky', duration: '4:06', position: 'left bottom' },
  { title: 'After Hours', artist: 'Neon Coast', duration: '3:27', position: 'right bottom' }
];
const input = $('input');
const format = $('select');
const quality = $('#options select:last-of-type');
const tracks = $('#tracks');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
let paused = reduced.matches;
let touring = false;
let timer;
let queue = [
  { song: library[0], type: 'MP3', quality: '320 kbps', percent: 64 },
  { song: library[1], type: 'MP4', quality: '1080p', percent: 32 },
  { song: library[2], type: 'MP3', quality: '192 kbps', percent: 100 }
];

function chooseQuality() {
  const audio = format.value === 'MP3';
  const choices = audio ? ['128 kbps', '192 kbps', '256 kbps', '320 kbps'] : ['480p', '720p', '1080p'];
  quality.replaceChildren(...choices.map(value => new Option(value)));
  quality.selectedIndex = audio ? 1 : 2;
}

function setView(results) {
  $('#results').setAttribute('aria-pressed', results);
  $('#queue').setAttribute('aria-pressed', !results);
  $('#options').hidden = !results;
  $('#status').hidden = results;
  $('#queue span').textContent = queue.length;
}

function row(song, index, subtitle, control, selectable = false) {
  const item = document.createElement(selectable ? 'label' : 'div');
  item.className = 'track';
  item.style.setProperty('--index', index);
  item.innerHTML = `<div class="cover" style="--position:${song.position}"></div>
    <div class="info"><b>${song.title}</b><small>${subtitle}</small>
      ${selectable ? '' : '<div class="meter"><div></div></div>'}
    </div>${control}`;
  return item;
}

function showResults() {
  setView(true);
  const query = input.value.toLowerCase().trim();
  const matches = library.filter(song => (song.title + ' ' + song.artist).toLowerCase().includes(query));
  tracks.replaceChildren(...matches.map((song, index) =>
    row(song, index, song.artist + ' · ' + song.duration,
      `<input type="checkbox" value="${library.indexOf(song)}">`, true)));
  if (!matches.length) {
    tracks.innerHTML = '<p class="empty">This demo only searches sample tracks. Clear the search to see them all.</p>';
  }
  updateSelection();
}

function updateSelection() {
  $('#save').disabled = !tracks.querySelector(':checked');
}

function showQueue() {
  setView(false);
  tracks.replaceChildren(...queue.map((job, index) =>
    row(job.song, index, [job.song.artist, job.type, job.quality].join(' · '),
      '<div class="progress"></div>')));
  paintProgress();
}

function paintProgress() {
  const pending = queue.filter(job => job.percent < 100);
  queue.forEach((job, index) => {
    const item = tracks.children[index];
    const value = item.querySelector('.progress');
    if (job.percent === 100) {
      if (item.classList.contains('done')) return;
      item.classList.add('done');
      value.innerHTML = '<svg role="img" aria-label="Saved"><use href="#check"/></svg>';
    } else {
      item.querySelector('.meter div').style.transform = 'scaleX(' + job.percent / 100 + ')';
      value.textContent = pending.indexOf(job) < 2 ? Math.floor(job.percent) + '%' : 'Waiting';
    }
  });
  const count = Math.min(2, pending.length);
  $('#status span').textContent = !count ? 'Demo complete' : paused ? 'Demo paused' :
    count === 1 ? '1 active download' : '2 active downloads';
  $('#pause').textContent = !count ? 'Replay queue' : paused ? 'Resume demo' : 'Pause demo';
}

function download() {
  queue = Array.from(tracks.querySelectorAll(':checked'), box => ({
    song: library[box.value], type: format.value, quality: quality.value, percent: 0
  }));
  paused = false;
  input.value = '';
  showQueue();
}

function toggleTour(active) {
  clearTimeout(timer);
  touring = active;
  $('.pointer').classList.remove('visible');
  $('#tour span').textContent = active ? 'Stop demo' : 'Watch demo';
  $('#tour use').setAttribute('href', active ? '#stop' : '#play');
}

function pointAt(target) {
  const pointer = $('.pointer');
  const box = target.getBoundingClientRect();
  const frame = $('.window').getBoundingClientRect();
  const x = box.left - frame.left + box.width / 2;
  const y = box.top - frame.top + box.height / 2;
  pointer.style.transform = `translate(${x}px, ${y}px)`;
  pointer.classList.add('visible');
}

function startTour() {
  toggleTour(true);
  input.value = '';
  format.value = 'MP3';
  chooseQuality();
  showResults();
  $('.window').scrollIntoView({ block: 'nearest', behavior: reduced.matches ? 'instant' : 'smooth' });
  const steps = [
    ...Array.from('Neon Coast', letter => [100, () => { input.value += letter; }]),
    [100, () => pointAt($('form button'))],
    [500, () => { showResults(); pointAt(tracks.querySelector('input')); }],
    [600, () => { tracks.querySelector('input').checked = true; updateSelection(); pointAt(tracks.querySelectorAll("input")[1]); }],
    [450, () => { tracks.querySelectorAll('input')[1].checked = true; pointAt(quality); }],
    [650, () => { quality.value = '320 kbps'; pointAt($('#save')); }],
    [700, () => { $('.pointer').classList.remove('visible'); download(); }]
  ];
  function next() {
    if (!steps.length) return;
    const [delay, action] = steps.shift();
    timer = setTimeout(() => { action(); next(); }, delay);
  }
  next();
}

$('#tour').onclick = () => {
  if (!touring) return startTour();
  toggleTour(false);
  paused = true;
  input.value = '';
  showQueue();
};
$('.window').addEventListener('pointerdown', () => toggleTour(false));
$('.window').addEventListener('keydown', () => toggleTour(false));
$('#results').onclick = showResults;
$('#queue').onclick = showQueue;
$('form').onsubmit = event => { event.preventDefault(); showResults(); };
input.addEventListener('input', () => {
  if (!input.value) showResults();
});
format.onchange = chooseQuality;
tracks.onchange = updateSelection;
$('#save').onclick = download;
$('#pause').onclick = () => {
  if (queue.every(job => job.percent === 100)) {
    queue.forEach(job => { job.percent = 0; });
    paused = false;
    showQueue();
  } else {
    paused = !paused;
    paintProgress();
  }
};
chooseQuality();
showQueue();
setInterval(() => {
  if (document.hidden || paused || $('#status').hidden) return;
  const active = queue.filter(job => job.percent < 100).slice(0, 2);
  if (!active.length) return;
  active.forEach((job, index) => {
    job.percent = Math.min(100, job.percent + (touring ? 6 : 1) * (index ? 1 : 1.5));
  });
  paintProgress();
  if (touring && queue.every(job => job.percent === 100)) toggleTour(false);
}, 350);
