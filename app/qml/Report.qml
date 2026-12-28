import QtQuick
import Serenity
import "words.js" as Words

/* How one session went, in numbers. What gets copied never has titles, addresses or accounts in it. */
Rectangle {
    id: card
    property var about: null
    property string heading
    readonly property bool live: !!about && about.live
    readonly property real small: 0.82 * Theme.base
    readonly property var lines: about ? [
        !live && ["Result", about.problem || about.how],
        !!about.reason && ["mpv’s reason", about.reason],
        !live && about.loaded && ["Stopped at", Words.clock(about.positionMs) + " of " + Words.clock(about.durationMs)],
        !live && ["When", Words.timeOfDay(about.at)],
        ["Video", Words.join([about.width && about.width + " × " + about.height, about.video, about.fps && about.fps.toFixed(3) + " fps", about.pixels])],
        ["Decoder", !about.decoder ? "" : about.decoder === "no" ? "Software" : "Hardware (" + about.decoder + ")"],
        ["Audio", Words.join([about.audio, about.channels && about.channels + " channels", about.sampleRate && about.sampleRate / 1000 + " kHz", about.audioLanguage])],
        ["Audio output", about.audioOutput],
        ["Subtitles", about.subtitles ? Words.join([about.subtitles, about.subtitleLanguage]) : about.video ? "None" : ""],
        ["Bitrate", Words.join([rate(about.videoBitrate, "video"), rate(about.audioBitrate, "audio")])],
        ["Buffer", about.buffer != null ? about.buffer.toFixed(1) + " s" : ""],
        ["Dropped frames", Words.join([count(about.droppedByOutput, "by display"), count(about.droppedByDecoder, "by decoder"), count(about.late, "late")])],
        ["Method", live || about.video ? "Direct play, original file" : ""],
        ["Display", Words.join([Screen.width * Screen.devicePixelRatio + " × " + Screen.height * Screen.devicePixelRatio, Core.refreshRate(app).toFixed(2) + " Hz"])],
        ["Graphics", Core.graphics],
        ["Desktop", Words.join([about.system, Core.desktop()])],
        ["Versions", Words.join(["Serenity " + about.serenity, about.mpv])]
    ].filter(line => line) : []
    readonly property var log: about && about.log || []
    function rate(bits, what) { return bits ? (bits / 1e6).toFixed(bits > 1e6 ? 1 : 2) + " Mbps " + what : "" }
    function count(number, what) { return number != null ? number + " " + what : "" }
    function report() {
        const name = live ? "Serenity, playing now" : about.problem ? "Serenity, playback problem" : "Serenity, last playback"
        return [name].concat(lines.map(line => line[0] + ": " + (line[1] || "not available")), log.length ? ["mpv said:"].concat(log.map(line => "  " + line)) : []).join("\n")
    }
    function copy() { Core.copy(report()); app.say({ text: "Copied. It has no titles, addresses or account names in it." }) }
    width: (live ? 33 : 42) * small
    height: column.implicitHeight + 36
    radius: 16
    color: live ? "#d8101418" : "#f2141a20"
    border.width: live ? 0 : 1
    border.color: Qt.rgba(1, 1, 1, 0.12)
    MouseArea { anchors.fill: parent }
    Column {
        id: column
        x: 20
        y: 18
        width: parent.width - 40
        spacing: 7
        T { visible: text !== ""; text: card.heading; font.pixelSize: 1.2 * Theme.base; font.weight: Font.DemiBold; bottomPadding: 6 }
        Repeater {
            model: card.lines
            Row {
                required property var modelData
                T { width: 9.6 * card.small; text: modelData[0]; color: Theme.quiet; font.pixelSize: card.small }
                T { width: column.width - 9.6 * card.small; text: modelData[1] || "Not available"; font.pixelSize: card.small; wrapMode: Text.WordWrap; opacity: modelData[1] ? 1 : 0.55 }
            }
        }
        T { visible: card.log.length > 0; topPadding: 6; text: "mpv said"; color: Theme.quiet; font.pixelSize: card.small }
        Repeater { model: card.live ? card.log.slice(0, 3) : card.log; T { required property var modelData; width: column.width; text: modelData; font.pixelSize: 0.92 * card.small; wrapMode: Text.Wrap; opacity: 0.85 } }
        Item { width: 1; height: 4 }
        Row {
            spacing: 8
            Btn { kind: card.live ? "soft" : "solid"; text: "Copy"; weight: Font.Medium; implicitHeight: 2.5 * Theme.base; onClicked: card.copy() }
            Btn { visible: !card.live; text: "Close"; weight: Font.Medium; implicitHeight: 2.5 * Theme.base; onClicked: app.report = null }
        }
    }
}
