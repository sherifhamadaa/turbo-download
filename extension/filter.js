// Same built-in rules as the app, so adult downloads are stopped even when
// the app is closed. The app adds a DNS-based check on top of these.
const TD_BLOCKED_TLDS = ["xxx", "porn", "sex", "adult"];
const TD_HOST_SUBSTRINGS = [
  "porn", "xvideo", "xnxx", "xhamster", "redtube", "youporn", "brazzers", "onlyfans",
  "chaturbate", "spankbang", "eporner", "hentai", "xxx", "camsoda", "stripchat",
  "bongacams", "livejasmin", "fansly", "rule34", "motherless", "tnaflix", "drtuber",
  "tube8", "hclips", "txxx", "erome", "faphouse", "manyvids", "clips4sale",
  "naughtyamerica", "realitykings", "bangbros", "mofos", "playboy", "camgirl", "milf",
  "fapello", "thothub", "nudevista", "sexvid", "sextube", "hqporner", "beeg.",
  "javhd", "javlibrary", "missav", "supjav", "jable.tv", "hanime", "noodlemagazine",
];
const TD_WORDS = [
  "porn", "porno", "pornhub", "xxx", "sex", "sexy", "nsfw", "hentai", "nude", "nudes",
  "naked", "milf", "xvideos", "xnxx", "onlyfans", "camgirl", "camgirls", "erotic",
  "erotica", "boobs", "pussy", "fuck", "fucking", "blowjob", "anal", "jav",
];
const TD_ARABIC = ["سكس", "اباحي", "إباحي", "اباحيه", "إباحية", "اباحية", "افلام_جنس", "افلام جنس", "عاري"];

function tdWords(s) {
  return s.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}
function tdTextBlocked(text) {
  let t = text || "";
  try { t = decodeURIComponent(t); } catch (e) {}
  t = t.toLowerCase();
  if (TD_ARABIC.some((w) => t.includes(w))) return true;
  return tdWords(t).some((w) => TD_WORDS.includes(w));
}
function tdUrlBlocked(raw) {
  if (!raw) return false;
  let u;
  try { u = new URL(raw); } catch (e) { return tdTextBlocked(raw); }
  const host = u.hostname.toLowerCase();
  const tld = host.replace(/\.$/, "").split(".").pop();
  if (TD_BLOCKED_TLDS.includes(tld)) return true;
  if (TD_HOST_SUBSTRINGS.some((s) => host.includes(s))) return true;
  if (tdWords(host).some((w) => TD_WORDS.includes(w))) return true;
  return tdTextBlocked(u.pathname + "?" + u.search);
}
