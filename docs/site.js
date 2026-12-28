{
  // Points the buttons straight at the newest files. Without this they lead to the release page.
  const buttons = document.querySelectorAll('[data-file]');
  if (buttons.length) {
    fetch('https://api.github.com/repos/kwe26/vrtalk/releases/latest', { headers: { Accept: 'application/vnd.github+json' } })
      .then(answer => (answer.ok ? answer.json() : Promise.reject(answer.status)))
      .then(release => {
        const own = 'https://github.com/kwe26/vrtalk/releases/download/';
        for (const kind of ['msi', 'apk']) {
          const file = release.assets.find(a => a.name.toLowerCase().endsWith('.' + kind) && a.browser_download_url.startsWith(own));
          if (!file) continue;
          document.querySelectorAll(`[data-file=${kind}]`).forEach(b => { b.href = file.browser_download_url; });
          document.querySelectorAll(`[data-size=${kind}]`).forEach(s => { s.textContent = `${file.name}, ${Math.round(file.size / 1e6)} MB`; });
        }
        document.querySelectorAll('[data-version]').forEach(s => { s.textContent = 'Version ' + String(release.tag_name).replace(/^v/, ''); });
      })
      .catch(() => {});
  }

  // The opening picture comes to life once its animation has loaded, unless less motion or data is wanted.
  const still = document.querySelector('.hero picture');
  if (still && !matchMedia('(prefers-reduced-motion:reduce)').matches && !navigator.connection?.saveData) {
    const tall = matchMedia('(max-width:760px)');
    const enliven = () => {
      const moving = new Image();
      moving.onload = () => {
        if (moving.src.includes('-tall') !== tall.matches) return;
        still.querySelector('source').srcset = moving.src;
        still.querySelector('img').src = moving.src;
      };
      moving.src = tall.matches ? 'img/ume-whisper-tall.gif' : 'img/ume-whisper.gif';
    };
    tall.addEventListener('change', enliven);
    if (document.readyState === 'complete') enliven();
    else addEventListener('load', enliven);
  }

  const worn = document.getElementById('worn');
  const choices = document.querySelectorAll('[data-outfit]');
  choices.forEach(choice => choice.addEventListener('click', () => {
    choices.forEach(c => c.setAttribute('aria-pressed', String(c === choice)));
    worn.src = `img/o-${choice.dataset.outfit}.webp`;
    worn.alt = `Ume in her study wearing: ${choice.textContent.toLowerCase()}`;
  }));

  const big = document.getElementById('big');
  if (big) {
    document.querySelectorAll('.pic').forEach(pic => pic.addEventListener('click', () => {
      const from = pic.querySelector('img'), to = big.querySelector('img');
      to.src = from.src;
      to.alt = from.alt;
      big.querySelector('p').textContent = pic.querySelector('span').textContent;
      big.showModal();
    }));
    big.addEventListener('click', e => { if (e.target === big || e.target.closest('button')) big.close(); });
  }
}
