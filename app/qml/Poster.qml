import QtQuick
import "words.js" as Words

Item {
    id: card
    property var title
    readonly property bool hovered: area.containsMouse
    implicitHeight: width * 1.5
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: Words.nameOf(title)
    Keys.onReturnPressed: app.open(title)

    Rectangle { anchors.fill: parent; radius: 10; color: Qt.rgba(1, 1, 1, 0.07) }
    T {
        visible: !art.ready
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 0.08 * parent.width }
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        maximumLineCount: 4
        font.weight: Font.DemiBold
        text: Words.nameOf(card.title)
    }
    Art { id: art; anchors.fill: parent; radius: 10; aim: 0.5; source: card.title.images.poster || ""; zoom: card.hovered ? 1.04 : 1 }
    Rectangle { anchors.fill: parent; anchors.margins: -4; radius: 14; color: "transparent"; border.width: 3; border.color: "#ffffff"; visible: card.activeFocus }
    MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: app.open(card.title) }
}
