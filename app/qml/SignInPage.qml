import QtQuick

Item {
    id: page
    property bool working: false
    property string problem
    function submit() {
        if (working) return
        working = true
        problem = ""
        app.ask("sign-in", { server: server.text, user: user.text, password: password.text }, answer => {
            page.working = false
            if (!answer.ok) return page.problem = answer.message
            password.text = ""
            app.signedIn(answer.value)
        })
    }
    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        y: 0.18 * parent.height
        width: Math.min(400, parent.width - 40)
        spacing: 6
        T { text: "Serenity"; font.pixelSize: 44; font.weight: Font.DemiBold }
        T { text: "Sign in to your Jellyfin server." }
        Item { width: 1; height: 16 }
        T { text: "Server address"; font.weight: Font.DemiBold }
        Field { id: server; width: parent.width; placeholderText: "192.168.1.10:8096"; focus: true; inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhUrlCharactersOnly; onAccepted: user.forceActiveFocus(); Accessible.name: "Server address" }
        Item { width: 1; height: 6 }
        T { text: "Username"; font.weight: Font.DemiBold }
        Field { id: user; width: parent.width; onAccepted: password.forceActiveFocus(); Accessible.name: "Username" }
        Item { width: 1; height: 6 }
        T { text: "Password"; font.weight: Font.DemiBold }
        Field { id: password; width: parent.width; echoMode: TextInput.Password; onAccepted: page.submit(); Accessible.name: "Password" }
        Item { width: 1; height: 12 }
        Btn { width: parent.width; kind: "solid"; text: page.working ? "Signing in…" : "Sign in"; enabled: !page.working; onClicked: page.submit() }
        T { visible: page.problem !== ""; width: parent.width; topPadding: 8; wrapMode: Text.WordWrap; text: page.problem; color: "#ffd27a" }
    }
    function begin() {
        server.forceActiveFocus()
        if (server.text === "") app.ask("last-account", {}, answer => {
            if (!answer.ok || !answer.value || server.text !== "") return
            server.text = answer.value.server
            user.text = answer.value.user
            password.forceActiveFocus()
        })
    }
    onVisibleChanged: if (visible) begin()
}
