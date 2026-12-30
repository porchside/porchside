const read = () => ({
  path: location.pathname,
  query: new URLSearchParams(location.search),
});

export const route = $state(read());

function update() {
  const now = read();
  route.path = now.path;
  route.query = now.query;
}

export function go(to: string, replace = false) {
  if (replace) history.replaceState(null, "", to);
  else {
    history.pushState(null, "", to);
    scrollTo(0, 0);
  }
  update();
}

addEventListener("popstate", update);

// Makes ordinary links move inside the app instead of loading a new page.
document.addEventListener("click", (event) => {
  const link = (event.target as Element).closest?.("a");
  const plain = !event.metaKey && !event.ctrlKey && !event.shiftKey && event.button === 0;
  if (!link || !plain || event.defaultPrevented || link.target || link.hasAttribute("download")) return;
  if (link.origin !== location.origin || link.pathname.startsWith("/api/")) return;
  event.preventDefault();
  go(link.pathname + link.search);
});
