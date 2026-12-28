import QtQuick
import "words.js" as Words

/* Can't decide? Something to watch, in the time there is. */
Item {
    id: pick
    readonly property bool filled: choice !== null || minutes > 0
    property real above: Theme.fluid(32, 0.026 * Theme.width, 84)
    property var suggestions: []
    property int minutes: 0
    property int at: 0
    property bool looking: false
    property real now: Date.now()
    readonly property var choice: suggestions.length ? suggestions[at % suggestions.length] : null
    readonly property var title: choice ? choice.title : null
    height: above + box.height

    function look() {
        looking = true
        const wanted = minutes
        app.ask("suggest", { minutes }, answer => {
            if (wanted !== pick.minutes) return
            pick.looking = false
            pick.at = 0
            if (answer.ok) pick.suggestions = answer.value
        })
    }
    Component.onCompleted: look()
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
            }
            T { width: parent.width; text: pick.title ? (pick.title.kind === "Episode" ? pick.title.show : pick.title.name) : pick.looking ? "Looking…" : "Nothing fits in " + Words.minutes(pick.minutes * 60000) + "."; font.pixelSize: Theme.fluid(28, 0.02 * Theme.width, 68); font.weight: Font.DemiBold; wrapMode: Text.WordWrap; maximumLineCount: 2 }
            T {
                visible: pick.choice !== null && pick.choice.leftMs > 0
                color: Qt.rgba(1, 1, 1, 0.9)
                font.weight: Font.Medium
                text: pick.choice ? Words.join([pick.title.kind === "Episode" && Words.place(pick.title), pick.choice.why === "started" ? Words.minutes(pick.choice.leftMs) + " left" : Words.minutes(pick.choice.leftMs), "ends at " + Words.timeOfDay(pick.now + pick.choice.leftMs)]) : ""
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
