import QtQuick
import QtQuick.Shapes

/* Only appears when waiting takes long enough to notice. */
Item {
    id: spinner
    property bool running
    property bool slow: false
    width: 56
    height: 56
    opacity: running && slow ? 1 : 0
    visible: opacity > 0
    onRunningChanged: { slow = false; if (running) wait.restart(); else wait.stop() }
    Behavior on opacity { NumberAnimation { duration: 200 } }
    Timer { id: wait; interval: 400; onTriggered: spinner.slow = true }
    Shape {
        anchors.fill: parent
        layer.enabled: true
        layer.samples: 4
        ShapePath { strokeWidth: 5; strokeColor: "#ffffff"; fillColor: "transparent"; capStyle: ShapePath.RoundCap; PathAngleArc { centerX: 28; centerY: 28; radiusX: 24; radiusY: 24; startAngle: 0; sweepAngle: 100 } }
        RotationAnimator on rotation { from: 0; to: 360; duration: 900; loops: Animation.Infinite; running: spinner.visible }
    }
}
