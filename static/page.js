// コードの色付けと Mermaid の図を、最初の表示と、ライブリロードで差し替えた本文にかける。
// htmx.onLoad は、ページを読み込んだときと、htmx が差し替えた要素ごとに呼ばれる。
// 404 のページ(ファイルが消えたとき)も差し替えるように、htmx の設定を <meta name="htmx-config"> で変えている。
// 通知を受ける属性は、差し替える <article> ではなく <body> に付ける。htmx は差し替えた要素に
// 受け口を付けるまで少し(settle の 20ms)待つので、<article> に付けると、その間の通知を取りこぼす。
mermaid.initialize({
  startOnLoad: false,
  theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "default",
});
htmx.onLoad((elt) => {
  elt.querySelectorAll("pre code").forEach((el) => hljs.highlightElement(el));
  mermaid.run({ nodes: elt.querySelectorAll(".mermaid") });
});
