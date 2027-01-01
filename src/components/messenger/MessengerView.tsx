import { MessagesSquare } from "lucide-react";
import "../../styles/messenger.css";
import { ConnectorsPanel } from "./ConnectorsPanel";

export function MessengerView() {
  return (
    <div className="zbMiddleBody">
      <div className="zbMessengerWrap">
        <div className="zbMessengerHeader">
          <div className="zbMessengerTitleRow">
            <MessagesSquare size={16} style={{ color: "var(--accent)" }} />
            <h2 className="zbCardTitle" style={{ fontSize: 15, margin: 0 }}>
              Messenger
            </h2>
          </div>
        </div>
        <ConnectorsPanel />
      </div>
    </div>
  );
}
