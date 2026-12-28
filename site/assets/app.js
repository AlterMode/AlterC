(() => {
  const modes = {
    keys: {
      angle: 0,
      index: '01 / 04',
      label: 'Mode 01 — Keys',
      name: 'Keys',
      desc: 'Press a shortcut, type a line, click what you see. The keyboard comes first, and every step stays local.'
    },
    voice: {
      angle: 90,
      index: '02 / 04',
      label: 'Mode 02 — Voice',
      name: 'Voice',
      desc: 'Speak an instruction and let a small local model turn it into text. Nothing large downloads until you ask.'
    },
    recipe: {
      angle: 180,
      index: '03 / 04',
      label: 'Mode 03 — Recipe',
      name: 'Recipe',
      desc: 'Save a sequence once. Scan, click, wait, and confirm in a single call, without sending a screenshot anywhere.'
    },
    agents: {
      angle: 270,
      index: '04 / 04',
      label: 'Mode 04 — Agents',
      name: 'Agents',
      desc: 'Turn on the optional MCP server and let an agent harness call the same skills. Off by default, never required.'
    }
  };

  const needle = document.getElementById('dial-needle');
  const dialMode = document.getElementById('dial-mode');
  const indexEl = document.getElementById('mode-index');
  const labelEl = document.getElementById('mode-label');
  const descEl = document.getElementById('mode-desc');
  const keys = Array.from(document.querySelectorAll('.mode-key'));
  if (!needle || !dialMode || !keys.length) return;

  function selectMode(id) {
    const mode = modes[id];
    if (!mode) return;
    keys.forEach((key) => {
      key.setAttribute('aria-pressed', key.dataset.mode === id ? 'true' : 'false');
    });
    needle.setAttribute('transform', `rotate(${mode.angle} 240 200)`);
    dialMode.textContent = mode.name;
    indexEl.textContent = mode.index;
    labelEl.textContent = mode.label;
    descEl.textContent = mode.desc;
  }

  keys.forEach((key, i) => {
    key.addEventListener('click', () => selectMode(key.dataset.mode));
    key.addEventListener('keydown', (event) => {
      if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft' && event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
      event.preventDefault();
      const step = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : -1;
      const next = keys[(i + step + keys.length) % keys.length];
      next.focus();
      selectMode(next.dataset.mode);
    });
  });
})();
