import QtQuick
import QtQuick.Controls.Basic

/* A choice from a list. options: [{ value, text }] */
Rectangle {
    id: drop
    property var options: []
    property var value
    property string prefix
    property string label
    property real most: 24 * Theme.base
    signal chosen(var value)
    readonly property var current: options.find(each => each.value === value)
    implicitHeight: 44
    implicitWidth: Math.min(most, text.implicitWidth + 58)
    radius: 12
    color: area.containsMouse || list.visible ? Qt.rgba(1, 1, 1, 0.24) : Theme.glass
    border.width: activeFocus ? 3 : 0
    border.color: "#ffffff"
    activeFocusOnTab: true
    Accessible.role: Accessible.ComboBox
    Accessible.name: label
    Keys.onReturnPressed: list.open()
    Keys.onSpacePressed: list.open()
    T { id: text; anchors { left: parent.left; leftMargin: 16; right: arrow.left; rightMargin: 10; verticalCenter: parent.verticalCenter } text: drop.current ? drop.prefix + (drop.prefix ? drop.current.text.toLowerCase() : drop.current.text) : "" }
    Glyph { id: arrow; anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter } name: "down"; size: 14 }
    MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: list.visible ? list.close() : list.open() }
    Choices { id: list; y: drop.height + 6; width: Math.max(drop.width, wanted); options: drop.options; value: drop.value; onChosen: value => { list.close(); if (value !== drop.value) drop.chosen(value) } }
}
