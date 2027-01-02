import QtQuick

/* An on and off switch. */
Item {
    id: flip
    property bool on
    property string label
    signal flipped(bool on)
    implicitWidth: 56
    implicitHeight: 44
    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: label
    Accessible.checked: on
    Keys.onSpacePressed: flipped(!on)
    Keys.onReturnPressed: flipped(!on)
    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        width: 56; height: 32; radius: 16
        color: flip.on ? "#ffffff" : Qt.rgba(1, 1, 1, 0.26)
        border.width: flip.activeFocus ? 3 : 0
        border.color: "#8fa3b0"
        Behavior on color { ColorAnimation { duration: 200 } }
        Rectangle { y: 4; x: flip.on ? 28 : 4; width: 24; height: 24; radius: 12; color: flip.on ? Theme.ink : "#ffffff"; Behavior on x { NumberAnimation { duration: 200 } } }
    }
    MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: flip.flipped(!flip.on) }
}
