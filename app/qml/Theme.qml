pragma Singleton
import QtQuick

/* Sizes follow the window's width, so a small window and a wide monitor both look right. */
QtObject {
    property real width: 1440
    property real scale: 1 // Posters and cards, from settings.
    property color ground: "#0b0c0e"
    Behavior on ground { ColorAnimation { duration: 1000 } }

    readonly property real base: fluid(15, 11.5 + 0.0035 * width, 23.5)
    readonly property real edge: fluid(20, 0.035 * width, 120)
    readonly property real gap: fluid(14, 0.01 * width, 34)
    readonly property real wide: scale * fluid(230, 0.174 * width, 598)
    readonly property real episode: scale * fluid(230, 0.152 * width, 523)
    readonly property real poster: scale * fluid(150, 0.109 * width, 374)
    readonly property real smallPoster: scale * fluid(128, 0.084 * width, 289)

    readonly property color ink: "#10161c"
    readonly property color text: "#ffffff"
    readonly property color quiet: Qt.rgba(1, 1, 1, 0.78)
    readonly property color glass: Qt.rgba(1, 1, 1, 0.16)
    readonly property color glassHover: Qt.rgba(1, 1, 1, 0.28)

    function fluid(least, wanted, most) { return Math.max(least, Math.min(wanted, most)) }
    function tint(alpha) { return Qt.rgba(ground.r, ground.g, ground.b, alpha) }
}
