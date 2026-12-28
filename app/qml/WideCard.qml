import QtQuick
import "words.js" as Words

/* A card that plays when clicked. In Continue watching it also has a menu. */
Item {
    id: card
    property var title
    /* An episode in its own show's list, so the show's name isn't needed. */
    property bool inShow: false
    readonly property bool episode: title.kind === "Episode"
    readonly property bool started: title.resumeMs > 0 && title.runtimeMs > 0
    readonly property string rest: Words.minutes(Math.max(0, title.runtimeMs - title.resumeMs))
    signal menu(real x, real y)
    implicitHeight: frame.height + 10 + captions.implicitHeight

    Item {
        id: frame
        width: parent.width
        height: width * 9 / 16
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: (card.started ? "Resume " : "Play ") + Words.nameOf(card.title)
        Keys.onReturnPressed: app.play(card.title)
        Keys.onMenuPressed: card.menu(width / 2, height / 2)
        Rectangle { anchors.fill: parent; radius: 10; color: Qt.rgba(1, 1, 1, 0.07) }
        T { visible: !art.ready; anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 16 } horizontalAlignment: Text.AlignHCenter; font.weight: Font.DemiBold; text: card.inShow ? card.title.name : Words.nameOf(card.title) }
        Art { id: art; anchors.fill: parent; radius: 10; aim: 0.5; source: Words.wide(card.title) || ""; zoom: area.containsMouse ? 1.04 : 1 }
        Item {
            // The bar follows the picture's rounded corners.
            visible: card.started
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 8 }
            height: 5
            Rectangle { anchors.fill: parent; radius: 2.5; color: Qt.rgba(0, 0, 0, 0.55) }
            Rectangle { height: parent.height; radius: 2.5; width: Math.max(5, parent.width * Math.min(1, card.title.resumeMs / Math.max(1, card.title.runtimeMs))) }
        }
        Rectangle {
            visible: card.title.pinned
            anchors { right: parent.right; top: parent.top; margins: 8 }
            width: 30; height: 30; radius: 15; color: Qt.rgba(0, 0, 0, 0.6)
            Glyph { anchors.centerIn: parent; name: "pin"; size: 16 }
        }
        Rectangle { anchors.fill: parent; anchors.margins: -4; radius: 14; color: "transparent"; border.width: 3; border.color: "#ffffff"; visible: frame.activeFocus }
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: mouse => mouse.button === Qt.RightButton ? card.menu(mouse.x, mouse.y) : app.play(card.title)
        }
    }
    Column {
        id: captions
        anchors { top: frame.bottom; topMargin: 10; left: parent.left; right: parent.right }
        Item {
            width: parent.width
            height: main.height
            Name {
                id: main
                width: parent.width - side.implicitWidth - 16
                text: card.inShow ? (card.title.episode != null ? card.title.episode + ". " : "") + card.title.name : Words.nameOf(card.title)
                wrapMode: card.inShow ? Text.WordWrap : Text.NoWrap
                maximumLineCount: card.inShow ? 2 : 1
                onClicked: card.inShow ? app.openEpisode(card.title) : app.open(card.title)
            }
            T {
                id: side
                anchors.right: parent.right
                color: Theme.quiet
                text: card.inShow ? (card.started ? card.rest + " left" : card.title.watched ? "Watched" : card.title.runtimeMs > 0 ? card.rest : "") : card.episode ? Words.place(card.title) : card.started ? card.rest + " left" : card.title.runtimeMs > 0 ? card.rest : ""
            }
        }
        Name { visible: card.episode && !card.inShow; width: parent.width; text: card.title.name; color: hovered ? "#ffffff" : Theme.quiet; onClicked: app.openEpisode(card.title) }
    }
}
