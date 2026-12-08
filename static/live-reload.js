// ライブリロード: 1 秒ごとに、開いているファイルの更新時刻を問い合わせ、変わっていたら再読み込みする。
// ファイルが消えると 404 で本文が空になり、値が変わるので、エラーページに切り替わる。
let lastMtime = null;
setInterval(async () => {
  try {
    const res = await fetch("/__skimd/mtime" + location.pathname);
    const mtime = await res.text();
    if (lastMtime !== null && mtime !== lastMtime) location.reload();
    lastMtime = mtime;
  } catch {
    // サーバーが止まっているときは、次の問い合わせを待つ
  }
}, 1000);
