import QtQuick
import QtQuick.Controls.Basic

/* A floating list to pick from. options: [{ value, text, heading }] */
Popup {
    id: menu
    property var options: []
    property var value
    property bool marks: true
    property real wanted: 200
    // Measured when it changes, so a long name never gets cut off.
    function fit() {
        let most = 0
        for (const each of options) most = Math.max(most, measure.advanceWidth(each.text))
        wanted = Math.min(most + (marks ? 70 : 48), 34 * Theme.base)
    }
    onOptionsChanged: fit()
    onAboutToShow: fit()
    signal chosen(var value)
    padding: 6
    margins: 10
    width: wanted
    height: Math.min(view.contentHeight + 12, 0.62 * (parent && parent.Window.height || 800))
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    FontMetrics { id: measure; font.family: "Albert Sans"; font.pixelSize: Theme.base; font.weight: Font.DemiBold }
    background: Rectangle { radius: 16; color: "#1b232b"; border.width: 1; border.color: Qt.rgba(1, 1, 1, 0.12) }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 120 } }
    exit: Transition { NumberAnimation { property: "opacity"; from: 1; to: 0; duration: 100 } }
    onOpened: { view.currentIndex = Math.max(0, options.findIndex(each => each.value === value)); view.positionViewAtIndex(view.currentIndex, ListView.Center); view.forceActiveFocus() }
    contentItem: ListView {
        id: view
        clip: true
        model: menu.options
        boundsBehavior: Flickable.StopAtBounds
        keyNavigationEnabled: true
        Keys.onReturnPressed: menu.chosen(menu.options[currentIndex].value)
        ScrollBar.vertical: ScrollBar { policy: view.contentHeight > view.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }
        Glide { view: view }
        delegate: Rectangle {
            required property var modelData
            required property int index
            width: ListView.view.width
            height: 42
            radius: 10
            color: area.containsMouse || (view.activeFocus && view.currentIndex === index && menu.marks) ? Qt.rgba(1, 1, 1, 0.13) : "transparent"
            Rectangle { visible: menu.marks && modelData.value === menu.value; x: 14; width: 8; height: 8; radius: 4; anchors.verticalCenter: parent.verticalCenter }
            T { anchors { left: parent.left; leftMargin: menu.marks ? 36 : 14; right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter } text: modelData.text; font.weight: modelData.value === menu.value ? Font.DemiBold : Font.Normal }
            MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: menu.chosen(modelData.value) }
        }
    }
}
