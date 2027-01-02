import QtQuick
import "words.js" as Words

/* Big artwork across the top, changing every few seconds. */
Item {
    id: bar
    property var titles: []
    property var watching: []
    property int at: 0
    onTitlesChanged: if (at >= titles.length) at = 0
    property bool active: true
    property bool expected: false
    readonly property var title: titles.length ? titles[at % titles.length] : null
    readonly property var started: title ? watching.find(each => Words.group(each) === title.id) : undefined
    height: title || expected ? Theme.fluid(500, 0.266 * Theme.width, 916) : 80
    onTitleChanged: if (title && active) app.shade(title.images.backdrop)
    onActiveChanged: if (title && active) app.shade(title.images.backdrop)

    HoverHandler { id: over }
    Timer { interval: 1000 * app.settings.rotateSeconds; running: bar.active && app.settings.rotateSeconds > 0 && bar.titles.length > 1 && !over.hovered && !app.playerOpen; repeat: true; onTriggered: bar.at = (bar.at + 1) % bar.titles.length }

    Repeater {
        model: bar.titles.length
        Art {
            required property int index
            readonly property int count: bar.titles.length
            readonly property int away: Math.min((index - bar.at + count) % count, (bar.at - index + count) % count)
            anchors.fill: parent
            wanted: Theme.width
            // Only this picture and its neighbors, so fifteen huge ones don't load at once.
            source: away <= 1 ? (bar.titles[index] || Words.blank).images.backdrop || "" : ""
            opacity: index === bar.at ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: 1100; easing.type: Easing.InOutQuad } }
        }
    }
    Shades { visible: bar.title !== null }
    Column {
        visible: bar.title !== null
        x: Theme.edge
        anchors { bottom: parent.bottom; bottomMargin: Theme.fluid(28, 0.024 * Theme.width, 84) }
        width: Theme.fluid(300, 0.34 * Theme.width, 1080)
        spacing: Theme.fluid(10, 0.007 * Theme.width, 22)
        Logo { title: bar.title }
        T { visible: text !== ""; width: Math.min(parent.width, 32 * Theme.base); text: bar.title ? bar.title.overview : ""; wrapMode: Text.WordWrap; maximumLineCount: 2; font.pixelSize: 1.08 * Theme.base; lineHeight: 1.25 }
        Row {
            spacing: 12
            topPadding: 6
            Btn { kind: "solid"; big: true; icon: "play"; text: (bar.started && bar.started.resumeMs ? "Resume" : "Play") + (bar.started && bar.started.kind === "Episode" ? " " + Words.place(bar.started) : ""); onClicked: app.play(bar.started || bar.title) }
            Btn { big: true; text: "Details"; onClicked: app.open(bar.title) }
            T { leftPadding: 6; anchors.verticalCenter: parent.verticalCenter; color: Qt.rgba(1, 1, 1, 0.86); text: bar.title ? Words.join([bar.title.year, bar.title.kind === "Movie" && bar.title.runtimeMs > 0 && Words.minutes(bar.title.runtimeMs)]) : "" }
        }
    }
    Row {
        visible: bar.titles.length > 1
        anchors { right: parent.right; rightMargin: Theme.edge; bottom: parent.bottom; bottomMargin: Theme.fluid(28, 0.024 * Theme.width, 84) }
        Repeater {
            model: bar.titles.length
            Item {
                required property int index
                width: dot.width + 8
                height: 44
                Rectangle { id: dot; anchors.centerIn: parent; height: 5; radius: 2.5; width: index === bar.at ? 44 : 10; opacity: index === bar.at ? 1 : 0.5; Behavior on width { NumberAnimation { duration: 400; easing.type: Easing.OutCubic } } }
                MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: bar.at = index }
            }
        }
    }
}
