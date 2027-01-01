import { coreApi } from "./api/apiCore";
import { extendedApi } from "./api/apiExtended";
import { systemApi } from "./api/apiSystem";
import { vaultApi } from "./api/apiVault";

export {
  ApiError,
  ensureApiConnection,
  getApiAuthHeaders,
  resolveApiUrl,
  resolveAuthenticatedUrl,
  type BootstrapResponse,
  type CredentialKind,
  type CredentialPublicRecord,
  type CredentialUpsertPayload,
  type MessagingConnectorKind,
  type MessagingConnectorLogEntry,
  type MessagingConnectorRecord,
  type MessagingConnectorUpsertPayload,
  type PowerShellRunResponse,
  type WorkflowEdge,
  type WorkflowExecutionRecord,
  type WorkflowLiveEvent,
  type WorkflowNode,
  type WorkflowNodeRun,
  type WorkflowRecord,
} from "./api/apiClient";

export const api = {
  ...coreApi,
  ...extendedApi,
  ...vaultApi,
  ...systemApi,
};
