import init, { errand } from "./tenths.js";

const files = new Map();
const changes = new Map();

self.localStorage = {
  get length() {
    return files.size;
  },
  key: (i) => [...files.keys()][i] ?? null,
  getItem: (name) => files.get(name) ?? null,
  setItem(name, text) {
    files.set(name, text);
    changes.set(name, text);
  },
  removeItem(name) {
    files.delete(name);
    changes.set(name, null);
  },
};

let ready;

onmessage = async ({ data }) => {
  if (data.module) {
    ready = init({ module_or_path: data.module });
    return;
  }
  await ready;
  files.clear();
  changes.clear();
  for (const [name, text] of data.files) files.set(name, text);
  const made = errand(data.run, data.work, data.one);
  postMessage({ made, changes: [...changes] }, [made.buffer]);
};
