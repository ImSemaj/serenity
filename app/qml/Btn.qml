import QtQuick

/* kind: solid, soft, dark, plain or bare. */
Rectangle {
    id: button
    property string text
    property string icon
    property string iconAfter
    property string kind: "soft"
    property bool big: false
    property bool round: false
    property bool on: false
    property real iconSize: big ? 20 : round ? 20 : 16
    property int weight: kind === "plain" ? Font.Medium : Font.DemiBold
    property string tip: text
    readonly property bool hovered: area.containsMouse
    readonly property color content: kind === "solid" ? Theme.ink : "#ffffff"
    signal clicked

    implicitHeight: big ? 56 : 44
    implicitWidth: round ? implicitHeight : row.implicitWidth + (big ? 3 : 2.4) * Theme.base
    radius: height / 2
    opacity: enabled ? 1 : 0.35
    color: kind === "solid" ? (hovered ? "#dfe6ea" : "#ffffff") : kind === "dark" ? Theme.ink : kind === "soft" ? (hovered ? Theme.glassHover : Theme.glass) : on ? Qt.rgba(1, 1, 1, 0.2) : hovered ? Qt.rgba(1, 1, 1, 0.14) : "transparent"
    border.width: activeFocus ? 3 : 0
    border.color: kind === "solid" ? "#7f8b93" : "#ffffff"
    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.name: tip
    Accessible.onPressAction: clicked()
    Keys.onReturnPressed: clicked()
    Keys.onSpacePressed: clicked()

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 0.6 * Theme.base
        Glyph { visible: button.icon !== ""; name: button.icon; size: button.iconSize; color: button.content; anchors.verticalCenter: parent.verticalCenter }
        T { visible: button.text !== "" && !button.round; text: button.text; color: button.content; font.weight: button.weight; font.pixelSize: button.big ? 1.05 * Theme.base : Theme.base; anchors.verticalCenter: parent.verticalCenter }
        Glyph { visible: button.iconAfter !== ""; name: button.iconAfter; size: button.iconSize; color: button.content; anchors.verticalCenter: parent.verticalCenter }
    }
    MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: button.clicked() }
}
