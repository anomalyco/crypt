// GENERATED FILE - do not edit. Run `bun run generate`.
// Source: spec/gmail-v1-discovery.json (revision 20260810)

export interface ParamDef {
  location: "path" | "query";
  type: "string" | "integer" | "boolean";
  required?: boolean;
  repeated?: boolean;
  enum?: string[];
  default?: string;
  format?: string;
  pattern?: string;
}

export interface RouteDef {
  /** Full method id, e.g. "gmail.users.messages.get" */
  id: string;
  httpMethod: string;
  /** Path template relative to service root, e.g. "gmail/v1/users/{userId}/messages/{id}" */
  path: string;
  parameterOrder: string[];
  params: Record<string, ParamDef>;
  requestSchema?: string;
  responseSchema?: string;
  scopes: string[];
  supportsMediaUpload?: boolean;
  mediaAccept?: string[];
  mediaMaxSize?: string;
}

export const DISCOVERY_REVISION = "20260810";
export const BASE_PATH = "";

/** OAuth2 scopes declared by the service. */
export const SCOPES = [
  "https://mail.google.com/",
  "https://www.googleapis.com/auth/gmail.addons.current.action.compose",
  "https://www.googleapis.com/auth/gmail.addons.current.message.action",
  "https://www.googleapis.com/auth/gmail.addons.current.message.metadata",
  "https://www.googleapis.com/auth/gmail.addons.current.message.readonly",
  "https://www.googleapis.com/auth/gmail.compose",
  "https://www.googleapis.com/auth/gmail.insert",
  "https://www.googleapis.com/auth/gmail.labels",
  "https://www.googleapis.com/auth/gmail.metadata",
  "https://www.googleapis.com/auth/gmail.modify",
  "https://www.googleapis.com/auth/gmail.readonly",
  "https://www.googleapis.com/auth/gmail.send",
  "https://www.googleapis.com/auth/gmail.settings.basic",
  "https://www.googleapis.com/auth/gmail.settings.sharing"
] as const;

/** Query parameters accepted by every method (Google API system parameters). */
export const GLOBAL_PARAMS: Record<string, ParamDef> = {
  "oauth_token": {
    "location": "query",
    "type": "string"
  },
  "fields": {
    "location": "query",
    "type": "string"
  },
  "callback": {
    "location": "query",
    "type": "string"
  },
  "access_token": {
    "location": "query",
    "type": "string"
  },
  "prettyPrint": {
    "location": "query",
    "type": "boolean",
    "default": "true"
  },
  "quotaUser": {
    "location": "query",
    "type": "string"
  },
  "upload_protocol": {
    "location": "query",
    "type": "string"
  },
  "key": {
    "location": "query",
    "type": "string"
  },
  "alt": {
    "location": "query",
    "type": "string",
    "enum": [
      "json",
      "media",
      "proto"
    ],
    "default": "json"
  },
  "uploadType": {
    "location": "query",
    "type": "string"
  },
  "$.xgafv": {
    "location": "query",
    "type": "string",
    "enum": [
      "1",
      "2"
    ]
  }
};

export const ROUTES: RouteDef[] = [
  {
    "id": "gmail.users.drafts.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/drafts",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Draft",
    "responseSchema": "Draft",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.action.compose",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify"
    ],
    "supportsMediaUpload": true,
    "mediaAccept": [
      "message/*"
    ],
    "mediaMaxSize": "36700160"
  },
  {
    "id": "gmail.users.drafts.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/drafts/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.action.compose",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.drafts.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/drafts/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "format": {
        "location": "query",
        "type": "string",
        "enum": [
          "minimal",
          "full",
          "raw",
          "metadata"
        ],
        "default": "full"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "Draft",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.drafts.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/drafts",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "pageToken": {
        "location": "query",
        "type": "string"
      },
      "maxResults": {
        "location": "query",
        "type": "integer",
        "default": "100",
        "format": "uint32"
      },
      "q": {
        "location": "query",
        "type": "string"
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "includeSpamTrash": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      }
    },
    "responseSchema": "ListDraftsResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.drafts.send",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/drafts/send",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Draft",
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.action.compose",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify"
    ],
    "supportsMediaUpload": true,
    "mediaAccept": [
      "message/*"
    ],
    "mediaMaxSize": "36700160"
  },
  {
    "id": "gmail.users.drafts.update",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/drafts/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Draft",
    "responseSchema": "Draft",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.action.compose",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify"
    ],
    "supportsMediaUpload": true,
    "mediaAccept": [
      "message/*"
    ],
    "mediaMaxSize": "36700160"
  },
  {
    "id": "gmail.users.getProfile",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/profile",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "Profile",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.history.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/history",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "maxResults": {
        "location": "query",
        "type": "integer",
        "default": "100",
        "format": "uint32"
      },
      "historyTypes": {
        "location": "query",
        "type": "string",
        "repeated": true,
        "enum": [
          "messageAdded",
          "messageDeleted",
          "labelAdded",
          "labelRemoved"
        ]
      },
      "pageToken": {
        "location": "query",
        "type": "string"
      },
      "startHistoryId": {
        "location": "query",
        "type": "string",
        "format": "uint64"
      },
      "labelId": {
        "location": "query",
        "type": "string"
      }
    },
    "responseSchema": "ListHistoryResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.labels.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/labels",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Label",
    "responseSchema": "Label",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.labels",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.labels.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/labels/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.labels",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.labels.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/labels/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "Label",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.labels",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.labels.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/labels",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "ListLabelsResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.labels",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.labels.patch",
    "httpMethod": "PATCH",
    "path": "gmail/v1/users/{userId}/labels/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Label",
    "responseSchema": "Label",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.labels",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.labels.update",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/labels/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Label",
    "responseSchema": "Label",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.labels",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.messages.attachments.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/messages/{messageId}/attachments/{id}",
    "parameterOrder": [
      "userId",
      "messageId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "messageId": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "MessagePartBody",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.message.action",
      "https://www.googleapis.com/auth/gmail.addons.current.message.readonly",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.messages.batchDelete",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/batchDelete",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "BatchDeleteMessagesRequest",
    "scopes": [
      "https://mail.google.com/"
    ]
  },
  {
    "id": "gmail.users.messages.batchModify",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/batchModify",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "BatchModifyMessagesRequest",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.messages.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/messages/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://mail.google.com/"
    ]
  },
  {
    "id": "gmail.users.messages.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/messages/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "format": {
        "location": "query",
        "type": "string",
        "enum": [
          "minimal",
          "full",
          "raw",
          "metadata"
        ],
        "default": "full"
      },
      "metadataHeaders": {
        "location": "query",
        "type": "string",
        "repeated": true
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.message.action",
      "https://www.googleapis.com/auth/gmail.addons.current.message.metadata",
      "https://www.googleapis.com/auth/gmail.addons.current.message.readonly",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.messages.import",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/import",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "deleted": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      },
      "processForCalendar": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      },
      "internalDateSource": {
        "location": "query",
        "type": "string",
        "enum": [
          "receivedTime",
          "dateHeader"
        ],
        "default": "dateHeader"
      },
      "neverMarkSpam": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      }
    },
    "requestSchema": "Message",
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.insert",
      "https://www.googleapis.com/auth/gmail.modify"
    ],
    "supportsMediaUpload": true,
    "mediaAccept": [
      "message/*"
    ],
    "mediaMaxSize": "157286400"
  },
  {
    "id": "gmail.users.messages.insert",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "deleted": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      },
      "internalDateSource": {
        "location": "query",
        "type": "string",
        "enum": [
          "receivedTime",
          "dateHeader"
        ],
        "default": "receivedTime"
      }
    },
    "requestSchema": "Message",
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.insert",
      "https://www.googleapis.com/auth/gmail.modify"
    ],
    "supportsMediaUpload": true,
    "mediaAccept": [
      "message/*"
    ],
    "mediaMaxSize": "157286400"
  },
  {
    "id": "gmail.users.messages.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/messages",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "pageToken": {
        "location": "query",
        "type": "string"
      },
      "labelIds": {
        "location": "query",
        "type": "string",
        "repeated": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "includeSpamTrash": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      },
      "maxResults": {
        "location": "query",
        "type": "integer",
        "default": "100",
        "format": "uint32"
      },
      "q": {
        "location": "query",
        "type": "string"
      }
    },
    "responseSchema": "ListMessagesResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.messages.modify",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/{id}/modify",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "ModifyMessageRequest",
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.messages.send",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/send",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Message",
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.action.compose",
      "https://www.googleapis.com/auth/gmail.compose",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.send"
    ],
    "supportsMediaUpload": true,
    "mediaAccept": [
      "message/*"
    ],
    "mediaMaxSize": "36700160"
  },
  {
    "id": "gmail.users.messages.trash",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/{id}/trash",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.messages.untrash",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/messages/{id}/untrash",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "Message",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.settings.cse.identities.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/cse/identities",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "CseIdentity",
    "responseSchema": "CseIdentity",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.identities.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/settings/cse/identities/{cseEmailAddress}",
    "parameterOrder": [
      "userId",
      "cseEmailAddress"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "cseEmailAddress": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.identities.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/cse/identities/{cseEmailAddress}",
    "parameterOrder": [
      "userId",
      "cseEmailAddress"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "cseEmailAddress": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "CseIdentity",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.identities.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/cse/identities",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "pageSize": {
        "location": "query",
        "type": "integer",
        "default": "20",
        "format": "int32"
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "pageToken": {
        "location": "query",
        "type": "string"
      }
    },
    "responseSchema": "ListCseIdentitiesResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.identities.patch",
    "httpMethod": "PATCH",
    "path": "gmail/v1/users/{userId}/settings/cse/identities/{emailAddress}",
    "parameterOrder": [
      "userId",
      "emailAddress"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "emailAddress": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "CseIdentity",
    "responseSchema": "CseIdentity",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.keypairs.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/cse/keypairs",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "chainValidation": {
        "location": "query",
        "type": "string",
        "enum": [
          "all",
          "none"
        ],
        "default": "all"
      }
    },
    "requestSchema": "CseKeyPair",
    "responseSchema": "CseKeyPair",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.keypairs.disable",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/cse/keypairs/{keyPairId}:disable",
    "parameterOrder": [
      "userId",
      "keyPairId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "keyPairId": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "DisableCseKeyPairRequest",
    "responseSchema": "CseKeyPair",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.keypairs.enable",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/cse/keypairs/{keyPairId}:enable",
    "parameterOrder": [
      "userId",
      "keyPairId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "keyPairId": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "EnableCseKeyPairRequest",
    "responseSchema": "CseKeyPair",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.keypairs.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/cse/keypairs/{keyPairId}",
    "parameterOrder": [
      "userId",
      "keyPairId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "keyPairId": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "CseKeyPair",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.keypairs.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/cse/keypairs",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "pageSize": {
        "location": "query",
        "type": "integer",
        "default": "20",
        "format": "int32"
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "pageToken": {
        "location": "query",
        "type": "string"
      }
    },
    "responseSchema": "ListCseKeyPairsResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.cse.keypairs.obliterate",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/cse/keypairs/{keyPairId}:obliterate",
    "parameterOrder": [
      "userId",
      "keyPairId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "keyPairId": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "ObliterateCseKeyPairRequest",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.delegates.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/delegates",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Delegate",
    "responseSchema": "Delegate",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.delegates.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/settings/delegates/{delegateEmail}",
    "parameterOrder": [
      "userId",
      "delegateEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "delegateEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.delegates.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/delegates/{delegateEmail}",
    "parameterOrder": [
      "userId",
      "delegateEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "delegateEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "Delegate",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.delegates.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/delegates",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "ListDelegatesResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.filters.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/filters",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "Filter",
    "responseSchema": "Filter",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.filters.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/settings/filters/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.filters.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/filters/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "Filter",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.filters.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/filters",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "ListFiltersResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.forwardingAddresses.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/forwardingAddresses",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "ForwardingAddress",
    "responseSchema": "ForwardingAddress",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.forwardingAddresses.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/settings/forwardingAddresses/{forwardingEmail}",
    "parameterOrder": [
      "userId",
      "forwardingEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "forwardingEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.forwardingAddresses.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/forwardingAddresses/{forwardingEmail}",
    "parameterOrder": [
      "userId",
      "forwardingEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "forwardingEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "ForwardingAddress",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.forwardingAddresses.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/forwardingAddresses",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "ListForwardingAddressesResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.getAutoForwarding",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/autoForwarding",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "AutoForwarding",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.getImap",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/imap",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "ImapSettings",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.getLanguage",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/language",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "LanguageSettings",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.getPop",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/pop",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "PopSettings",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.getVacation",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/vacation",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "VacationSettings",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.create",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/sendAs",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "SendAs",
    "responseSchema": "SendAs",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "SendAs",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/sendAs",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "ListSendAsResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.patch",
    "httpMethod": "PATCH",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "SendAs",
    "responseSchema": "SendAs",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.smimeInfo.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}/smimeInfo/{id}",
    "parameterOrder": [
      "userId",
      "sendAsEmail",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.smimeInfo.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}/smimeInfo/{id}",
    "parameterOrder": [
      "userId",
      "sendAsEmail",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "responseSchema": "SmimeInfo",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.smimeInfo.insert",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}/smimeInfo",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "SmimeInfo",
    "responseSchema": "SmimeInfo",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.smimeInfo.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}/smimeInfo",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "ListSmimeInfoResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly",
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.smimeInfo.setDefault",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}/smimeInfo/{id}/setDefault",
    "parameterOrder": [
      "userId",
      "sendAsEmail",
      "id"
    ],
    "params": {
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.update",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "SendAs",
    "responseSchema": "SendAs",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic",
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.sendAs.verify",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/settings/sendAs/{sendAsEmail}/verify",
    "parameterOrder": [
      "userId",
      "sendAsEmail"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "sendAsEmail": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.updateAutoForwarding",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/settings/autoForwarding",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "AutoForwarding",
    "responseSchema": "AutoForwarding",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.sharing"
    ]
  },
  {
    "id": "gmail.users.settings.updateImap",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/settings/imap",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "ImapSettings",
    "responseSchema": "ImapSettings",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.updateLanguage",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/settings/language",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "LanguageSettings",
    "responseSchema": "LanguageSettings",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.updatePop",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/settings/pop",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "PopSettings",
    "responseSchema": "PopSettings",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.settings.updateVacation",
    "httpMethod": "PUT",
    "path": "gmail/v1/users/{userId}/settings/vacation",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "VacationSettings",
    "responseSchema": "VacationSettings",
    "scopes": [
      "https://www.googleapis.com/auth/gmail.settings.basic"
    ]
  },
  {
    "id": "gmail.users.stop",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/stop",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.threads.delete",
    "httpMethod": "DELETE",
    "path": "gmail/v1/users/{userId}/threads/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "scopes": [
      "https://mail.google.com/"
    ]
  },
  {
    "id": "gmail.users.threads.get",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/threads/{id}",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      },
      "format": {
        "location": "query",
        "type": "string",
        "enum": [
          "full",
          "metadata",
          "minimal"
        ],
        "default": "full"
      },
      "metadataHeaders": {
        "location": "query",
        "type": "string",
        "repeated": true
      }
    },
    "responseSchema": "Thread",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.addons.current.message.action",
      "https://www.googleapis.com/auth/gmail.addons.current.message.metadata",
      "https://www.googleapis.com/auth/gmail.addons.current.message.readonly",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.threads.list",
    "httpMethod": "GET",
    "path": "gmail/v1/users/{userId}/threads",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "maxResults": {
        "location": "query",
        "type": "integer",
        "default": "100",
        "format": "uint32"
      },
      "q": {
        "location": "query",
        "type": "string"
      },
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "includeSpamTrash": {
        "location": "query",
        "type": "boolean",
        "default": "false"
      },
      "pageToken": {
        "location": "query",
        "type": "string"
      },
      "labelIds": {
        "location": "query",
        "type": "string",
        "repeated": true
      }
    },
    "responseSchema": "ListThreadsResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  },
  {
    "id": "gmail.users.threads.modify",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/threads/{id}/modify",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "requestSchema": "ModifyThreadRequest",
    "responseSchema": "Thread",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.threads.trash",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/threads/{id}/trash",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "Thread",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.threads.untrash",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/threads/{id}/untrash",
    "parameterOrder": [
      "userId",
      "id"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      },
      "id": {
        "location": "path",
        "type": "string",
        "required": true
      }
    },
    "responseSchema": "Thread",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.modify"
    ]
  },
  {
    "id": "gmail.users.watch",
    "httpMethod": "POST",
    "path": "gmail/v1/users/{userId}/watch",
    "parameterOrder": [
      "userId"
    ],
    "params": {
      "userId": {
        "location": "path",
        "type": "string",
        "required": true,
        "default": "me"
      }
    },
    "requestSchema": "WatchRequest",
    "responseSchema": "WatchResponse",
    "scopes": [
      "https://mail.google.com/",
      "https://www.googleapis.com/auth/gmail.metadata",
      "https://www.googleapis.com/auth/gmail.modify",
      "https://www.googleapis.com/auth/gmail.readonly"
    ]
  }
];
