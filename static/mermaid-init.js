// Mermaid の図を、ページの読み込み後に描く(startOnLoad)。色はダークモードに合わせる。
mermaid.initialize({
  startOnLoad: true,
  theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "default",
});
