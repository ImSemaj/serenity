import QtQuick
import "words.js" as Words

/* Can't decide? Something to watch, in the time there is. */
Item {
    id: pick
    /* Also without a suggestion, because the choices above it can still find one. */
    property bool filled: false
    property real above: Theme.fluid(32, 0.026 * Theme.width, 84)
    property var suggestions: []
    property int minutes: 0
    /* "anything", "again", or a collection's ID. */
    property string among: "anything"
    property var collections: []
    property int at: 0
    property bool looking: false
    property int round: 0
    property real now: Date.now()
    readonly property var choice: suggestions.length ? suggestions[at % suggestions.length] : null
    readonly property var title: choice ? choice.title : null
    height: above + box.height

    function look() {
        looking = true
        const mine = ++round
        app.ask("suggest", { minutes, among: among === "anything" || among === "again" ? among : { collection: among } }, answer => {
            if (mine !== pick.round) return
            pick.looking = false
            pick.at = 0
            if (answer.ok) { pick.suggestions = answer.value; pick.filled = true }
        })
    }
    Component.onCompleted: { look(); app.ask("all-collections", {}, answer => { if (answer.ok) pick.collections = answer.value }) }
    Connections { target: app; function onSourcesChanged() { pick.look() } }
    Timer { interval: 30000; running: pick.visible; repeat: true; onTriggered: pick.now = Date.now() }

    Item {
        id: box
        y: pick.above
        x: Theme.edge
        width: parent.width - 2 * Theme.edge
        height: Math.max(Theme.fluid(360, 0.16 * Theme.width, 550), words.implicitHeight + 2 * words.y0)
        Rectangle { anchors.fill: parent; radius: 18; color: Qt.rgba(1, 1, 1, 0.06) }
        Art { anchors.fill: parent; radius: 18; wanted: Theme.width; source: pick.title ? pick.title.images.backdrop || "" : "" }
        Rectangle {
            anchors.fill: parent
            radius: 18
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Theme.tint(0.92) }
                GradientStop { position: 0.4; color: Theme.tint(0.6) }
                GradientStop { position: 0.75; color: Theme.tint(0) }
            }
        }
        Column {
            id: words
            readonly property real y0: Theme.fluid(24, 0.022 * Theme.width, 76)
            anchors { left: parent.left; bottom: parent.bottom; margins: y0 }
            width: Math.min(1100, parent.width - 2 * y0)
            spacing: 12
            T { text: "Can’t decide?"; font.pixelSize: 1.3 * Theme.base; font.weight: Font.DemiBold }
            Flow {
                width: parent.width
                spacing: 8
                Repeater {
                    model: [{ minutes: 0, text: "Any length" }, { minutes: 30, text: "30 min" }, { minutes: 60, text: "1 hour" }, { minutes: 120, text: "2 hours" }]
                    Btn { required property var modelData; kind: pick.minutes === modelData.minutes ? "solid" : "soft"; weight: Font.Medium; text: modelData.text; onClicked: { own.text = ""; pick.minutes = modelData.minutes; pick.look() } }
                }
                Field { id: own; width: 128; implicitHeight: 44; corner: 22; placeholderText: "Minutes"; validator: IntValidator { bottom: 1; top: 999 } onAccepted: { pick.minutes = Number(text); pick.look() } Accessible.name: "Minutes you have" }
                Drop {
                    label: "What to choose from"
                    radius: 22
                    value: pick.among
                    options: [{ value: "anything", text: "Anything" }, { value: "again", text: "Seen, but not lately" }].concat(pick.collections.map(each => ({ value: each.id, text: each.name })))
                    onChosen: among => { pick.among = among; pick.look() }
                }
            }
            T { width: parent.width; text: pick.title ? (pick.title.kind === "Episode" ? pick.title.show : pick.title.name) : pick.looking ? "Looking…" : pick.minutes > 0 ? "Nothing fits in " + Words.minutes(pick.minutes * 60000) + "." : pick.among === "again" ? "Nothing you finished over six months ago." : pick.among === "anything" ? "Nothing new to suggest." : "Nothing in this collection."; font.pixelSize: Theme.fluid(28, 0.02 * Theme.width, 68); font.weight: Font.DemiBold; wrapMode: Text.WordWrap; maximumLineCount: 2 }
            T {
                visible: text !== ""
                color: Qt.rgba(1, 1, 1, 0.9)
                font.weight: Font.Medium
                text: {
                    if (!pick.choice) return ""
                    const left = pick.choice.leftMs, length = left > 0 && Words.minutes(left)
                    return Words.join([pick.title.kind === "Episode" && Words.place(pick.title), length && (pick.choice.why === "started" ? length + " left" : length), length && "ends at " + Words.timeOfDay(pick.now + left), pick.choice.why === "again" && pick.title.lastPlayed > 0 && "last watched in " + Words.month(pick.title.lastPlayed)])
                }
            }
            T { visible: pick.title !== null && text !== ""; width: Math.min(parent.width, 34 * Theme.base); text: pick.title ? pick.title.overview : ""; wrapMode: Text.WordWrap; maximumLineCount: 2; lineHeight: 1.25 }
            Row {
                visible: pick.title !== null
                spacing: 12
                Btn { visible: pick.suggestions.length > 1; kind: "solid"; text: "Pick another"; onClicked: pick.at = (pick.at + 1) % pick.suggestions.length }
                Btn { icon: "play"; text: pick.choice && pick.choice.why === "started" ? "Resume" : "Play"; visible: pick.title !== null && pick.title.kind !== "Series"; onClicked: app.play(pick.title) }
                Btn { text: "Details"; onClicked: app.open(pick.title) }
            }
        }
    }
}
