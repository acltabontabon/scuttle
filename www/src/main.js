/**
 * The page works without any of this: the links are real links and the
 * illustration is an ordinary table. Each piece starts on its own, so one that
 * fails takes nothing with it.
 */
import { setUpDemo } from './demo.js';
import { setUpDownloads } from './downloads.js';

function setUpCopy() {
  const button = document.getElementById('copy');
  const text = document.getElementById('brew')?.textContent;
  if (!button || !text || !navigator.clipboard) return;
  button.hidden = false;
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = 'Copied';
    } catch {
      button.textContent = 'Select and copy it';
    }
    setTimeout(() => {
      button.textContent = 'Copy';
    }, 1800);
  });
}

for (const start of [setUpDemo, setUpCopy, setUpDownloads]) {
  try {
    void Promise.resolve(start()).catch((error) => console.warn(error));
  } catch (error) {
    console.warn(error);
  }
}
