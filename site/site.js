const braid = document.querySelector('#braid');
for (let i = -18; i <= 18; i++) {
  const line = document.createElementNS(braid.namespaceURI, 'use');
  line.setAttribute('href', '#flow');
  line.setAttribute('transform', 'translate(' + (i * 6) + ' ' + (i * 5) + ')');
  line.setAttribute('opacity', 0.75 - Math.abs(i) * 0.033);
  braid.appendChild(line);
}
const commands = document.querySelector('#commands');
const file = document.querySelector('#file');
const copy = document.querySelector('#copy');
const template = commands.textContent;
document.querySelectorAll('[data-arch]').forEach(button => {
  button.onclick = () => {
    document.querySelectorAll('[data-arch]').forEach(b => b.setAttribute('aria-pressed', b === button));
    commands.textContent = template.replaceAll('x86_64', button.dataset.arch);
    const archive = commands.textContent.split('\n')[0].split(' ').pop();
    file.href = new URL(archive, file.href);
    file.textContent = '↓ ' + archive;
    copy.textContent = 'Copy commands';
  };
});
copy.onclick = async () => {
  try {
    await navigator.clipboard.writeText(commands.textContent);
    copy.textContent = 'Copied ✓';
  } catch {
    const selection = window.getSelection();
    selection.selectAllChildren(commands);
    copy.textContent = 'Selected — copy with your keyboard';
  }
};
