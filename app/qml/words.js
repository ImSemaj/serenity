.pragma library
const blank = { id: "", kind: "Movie", name: "", show: "", overview: "", resumeMs: 0, runtimeMs: 0, watched: false, pinned: false, images: {}, role: "" }
function same(a, b) { return JSON.stringify(a) === JSON.stringify(b) }
function place(title) { return title.season != null && title.episode != null ? "S" + title.season + " E" + title.episode : "Special" }
function minutes(ms) {
    const total = Math.max(1, Math.round(ms / 60000)), hours = Math.floor(total / 60), rest = total % 60
    return hours ? hours + " h" + (rest ? " " + rest + " min" : "") : total + " min"
}
function clock(ms) {
    const total = Math.floor(Math.max(0, ms) / 1000), pad = part => String(part).padStart(2, "0")
    const hours = Math.floor(total / 3600), mins = Math.floor(total / 60) % 60, seconds = total % 60
    return hours ? hours + ":" + pad(mins) + ":" + pad(seconds) : mins + ":" + pad(seconds)
}
function timeOfDay(at) { return Qt.formatTime(new Date(at), Qt.locale().timeFormat(1).replace(/:ss/, "")) }
function month(at) { return Qt.formatDate(new Date(at), "MMMM yyyy") }
function nameOf(title) { return title.kind === "Episode" ? title.show : title.name }
function group(title) { return title.showId || title.id }
/* An episode's own picture comes first, because that's where custom title cards are. */
function wide(title) { const { still, backdrop } = title.images; return title.kind === "Episode" ? (still || backdrop) : (backdrop || still) }
function join(parts, by) { return parts.filter(part => part).join(by === undefined ? ", " : by) }
function season(number) { return number ? "Season " + number : "Specials" }
