import QtQuick
import QtQuick.Controls.Basic

Btn {
    id: button
    kind: "bare"
    round: true
    iconSize: 22
    implicitHeight: 52
    activeFocusOnTab: false
    ToolTip {
        visible: button.hovered && !button.on
        delay: 500
        y: -height - 4
        padding: 8
        contentItem: T { text: button.tip; font.pixelSize: 0.92 * Theme.base }
        background: Rectangle { radius: 8; color: "#e01b232b" }
    }
}
