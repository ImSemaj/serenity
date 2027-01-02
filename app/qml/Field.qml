import QtQuick
import QtQuick.Controls.Basic

TextField {
    id: field
    property real corner: 12
    implicitHeight: 46
    leftPadding: 16
    rightPadding: 16
    color: "#ffffff"
    placeholderTextColor: Qt.rgba(1, 1, 1, 0.6)
    font.pixelSize: Theme.base
    font.weight: Font.Normal
    verticalAlignment: TextInput.AlignVCenter
    selectByMouse: true
    selectionColor: "#5d7f92"
    background: Rectangle { radius: field.corner; color: Qt.rgba(1, 1, 1, 0.13); border.width: field.activeFocus ? 2 : 0; border.color: "#ffffff" }
}
