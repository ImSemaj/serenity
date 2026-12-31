import QtQuick

/* Darkens the left and the bottom of a big picture, so text stays readable, and the top a little for the buttons there. */
Item {
    anchors.fill: parent
    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Theme.tint(0.88) }
            GradientStop { position: 0.34; color: Theme.tint(0.45) }
            GradientStop { position: 0.64; color: Theme.tint(0) }
        }
    }
    Rectangle {
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: 0.46 * parent.height + 1
        gradient: Gradient {
            GradientStop { position: 0; color: Theme.tint(0) }
            GradientStop { position: 1; color: Theme.tint(1) }
        }
    }
    Rectangle {
        width: parent.width
        height: Math.min(150, parent.height)
        gradient: Gradient {
            GradientStop { position: 0; color: Theme.tint(0.62) }
            GradientStop { position: 0.45; color: Theme.tint(0.4) }
            GradientStop { position: 1; color: Theme.tint(0) }
        }
    }
}
