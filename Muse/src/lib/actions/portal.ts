// Svelte 5 attachment: moves a floating overlay element (context menu, popover,
// autocomplete dropdown) directly onto `document.body` while mounted so
// `position: fixed` is always anchored to the viewport instead of a
// `backdrop-filter` / `transform` ancestor.

export function portal(node: HTMLElement): () => void {
  document.body.appendChild(node);
  return () => {
    if (node.parentNode) {
      node.parentNode.removeChild(node);
    }
  };
}
