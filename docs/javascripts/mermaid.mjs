import mermaid from "https://cdn.jsdelivr.net/npm/mermaid@11.17.2/dist/mermaid.esm.min.mjs";

// Draws the ```` ```mermaid ```` blocks that `mkdocs.yml` turns into
// `<pre class="mermaid">`. Rendering happens here rather than at build time so
// that the build fetches nothing and a reader with no network is left with the
// diagram source instead of a blank space.
//
// The version is pinned and lives in one place, this file: a major of mermaid is
// a different rendering engine, and one that moves under `latest` changes every
// diagram on the site without changing a line of the repository.

mermaid.initialize({
  startOnLoad: false,
  // Material has a light scheme and a dark one, and the diagrams cannot be
  // recoloured after they are drawn. The operating system's preference is the
  // only signal available here that matches the palette Material picks on load;
  // a reader who flips the toggle keeps the diagrams they arrived with.
  theme: window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "default",
});

for (const [index, block] of document.querySelectorAll("pre.mermaid").entries()) {
  try {
    const { svg } = await mermaid.render(`pact-mermaid-${index}`, block.textContent);
    block.innerHTML = svg;
    block.classList.add("mermaid-rendered");
  } catch (error) {
    // A diagram that fails to parse is a docs bug, not a reader's problem: leave
    // the block as source and say so in the console rather than swallowing it.
    console.error("mermaid: could not render diagram", index, error);
  }
}
