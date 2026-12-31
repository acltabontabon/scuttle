/**
 * A repository that fills up while it is worked on, and what Scuttle would
 * say about each part. The sizes are made up; the rules are the application's
 * (docs/detection.md):
 *
 *   - a build nothing wrote to for two weeks is recommended, whatever else
 *     goes on in the project;
 *   - what is part of current work is only ever up for review;
 *   - source is never listed, and neither is a worktree itself.
 */
const SETTLED = 14;

export function begin() {
  return {
    day: 42,
    compiler: 3,
    trees: 1,
    pieces: [
      { id: 'source', name: 'Source, history and assets', size: 1.4, idle: 0 },
      { id: 'build-3', name: 'Debug build', size: 24.6, idle: 0 },
      { id: 'build-2', name: 'Output of an older compiler', size: 28.3, idle: 21 },
      { id: 'tree-1', name: 'Build in a quiet worktree', size: 9.8, idle: 31 },
    ],
  };
}

export function verdict(piece) {
  if (piece.id === 'source') return { state: 'kept', text: 'Never listed' };
  if (piece.idle >= SETTLED) return { state: 'recommended', text: 'Recommended' };
  return { state: 'review', text: piece.idle === 0 ? 'Review: in use' : 'Review: recent' };
}

export const total = (state) => state.pieces.reduce((sum, piece) => sum + piece.size, 0);
export const spare = (state) =>
  state.pieces.filter((piece) => verdict(piece).state === 'recommended');

const later = (state, days) => ({
  ...state,
  day: state.day + days,
  pieces: state.pieces.map((piece) =>
    piece.id === 'source' ? piece : { ...piece, idle: piece.idle + days },
  ),
});

/** One day at work, two weeks away, or a cleanup. Nothing is changed in place. */
export function step(state, what) {
  switch (what) {
    case 'build': {
      const next = later(state, 1);
      const id = `build-${state.compiler}`;
      const known = next.pieces.find((piece) => piece.id === id);
      const built = { id, name: 'Debug build', size: known ? known.size + 1.7 : 13.2, idle: 0 };
      return {
        state: {
          ...next,
          pieces: known
            ? next.pieces.map((piece) => (piece.id === id ? built : piece))
            : [next.pieces[0], built, ...next.pieces.slice(1)],
        },
        said: known
          ? 'The build you use keeps growing. It is part of current work, so it is not recommended.'
          : 'A new compiler builds everything once more, next to what the last one made.',
      };
    }
    case 'update': {
      const old = `build-${state.compiler}`;
      return {
        state: {
          ...state,
          compiler: state.compiler + 1,
          pieces: state.pieces.map((piece) =>
            piece.id === old ? { ...piece, name: 'Output of an older compiler' } : piece,
          ),
        },
        said: 'What the last compiler made is of no use to the new one. It stays under review until it has settled.',
      };
    }
    case 'worktree': {
      const next = later(state, 1);
      const trees = state.trees + 1;
      return {
        state: {
          ...next,
          trees,
          pieces: [
            ...next.pieces,
            { id: `tree-${trees}`, name: 'Build in another worktree', size: 9.8, idle: 0 },
          ],
        },
        said: 'A second checkout builds everything again. The checkout is yours; only the build in it is ever offered.',
      };
    }
    case 'wait': {
      const next = later(state, SETTLED);
      return {
        state: next,
        said: 'Two weeks without a build. What nothing has written to is recommended now, and can be made again.',
      };
    }
    case 'clean': {
      const gone = spare(state);
      const bytes = gone.reduce((sum, piece) => sum + piece.size, 0);
      return {
        state: { ...state, pieces: state.pieces.filter((piece) => !gone.includes(piece)) },
        said: `${bytes.toFixed(1)} GB moved to quarantine. Your source and your current work are where they were, and all of it can be restored.`,
      };
    }
    default:
      return { state, said: '' };
  }
}

export function setUpDemo() {
  const at = (id) => document.getElementById(id);
  const actions = at('demo-actions');
  if (!actions) return;
  let state = begin();

  const draw = () => {
    at('demo-total').textContent = `${total(state).toFixed(1)} GB`;
    at('demo-day').textContent = `day ${state.day}`;
    at('demo-bar').replaceChildren(
      ...state.pieces.map((piece) => {
        const part = document.createElement('i');
        part.dataset.state = verdict(piece).state;
        part.style.flexGrow = String(piece.size);
        return part;
      }),
    );
    at('demo-rows').replaceChildren(
      ...state.pieces.map((piece) => {
        const { state: level, text } = verdict(piece);
        const row = document.createElement('tr');
        const name = document.createElement('th');
        name.scope = 'row';
        name.textContent = piece.name;
        const size = document.createElement('td');
        size.textContent = `${piece.size.toFixed(1)} GB`;
        const said = document.createElement('td');
        said.dataset.state = level;
        said.textContent = text;
        row.append(name, size, said);
        return row;
      }),
    );
    actions.querySelector('[data-do="clean"]').disabled = spare(state).length === 0;
    // Enough to make the point; a longer list would only push the page down.
    actions.querySelector('[data-do="worktree"]').disabled = state.pieces.length >= 6;
    actions.querySelector('[data-do="update"]').disabled =
      state.pieces.length >= 6 ||
      !state.pieces.some((piece) => piece.id === `build-${state.compiler}`);
  };

  actions.hidden = false;
  actions.addEventListener('click', (event) => {
    const what = event.target.closest('button')?.dataset.do;
    if (!what) return;
    const next = step(state, what);
    state = next.state;
    draw();
    at('demo-say').textContent = next.said;
  });
}
