// Reads the request bodies that browser smokes inspect, in either carrier (#888). The Web sends
// Product commands as Protobuf by default; the smokes keep asserting the same JSON-shaped values.
// Only the wire types these requests use occur here: varint (0) and length-delimited (2).

const VISIBILITY = { 1: 'everyone', 2: 'self' };

export const isProtobuf = request => Object.entries(request.headers ?? {})
  .some(([name, value]) => name.toLowerCase() === 'content-type' && String(value).toLowerCase().startsWith('application/protobuf'));

function bytes(request) {
  if (request.postDataEntries?.length) {
    return Buffer.concat(request.postDataEntries.map(entry => Buffer.from(entry.bytes ?? '', 'base64')));
  }
  return request.postData === undefined ? null : Buffer.from(request.postData, 'utf8');
}

function varint(buffer, cursor) {
  let value = 0n;
  for (let shift = 0n; shift < 64n; shift += 7n) {
    const byte = buffer[cursor.at++];
    if (byte === undefined) throw new Error('truncated protobuf varint');
    value |= BigInt(byte & 0x7f) << shift;
    if ((byte & 0x80) === 0) return value;
  }
  throw new Error('protobuf varint too long');
}

// `schema` maps a field number to [name, type]; type is 'string', 'int', 'bool', 'visibility',
// a nested schema, or a function of the raw value for a oneof arm sharing a JSON name.
function decode(buffer, schema) {
  const out = {};
  for (const [name, type] of Object.values(schema)) {
    if (type === 'bool_default') out[name] = false;
  }
  const cursor = { at: 0 };
  while (cursor.at < buffer.length) {
    const key = Number(varint(buffer, cursor));
    const wire = key & 7;
    let raw;
    if (wire === 0) raw = varint(buffer, cursor);
    else if (wire === 2) {
      const length = Number(varint(buffer, cursor));
      raw = buffer.subarray(cursor.at, cursor.at + length);
      cursor.at += length;
    } else throw new Error(`unexpected protobuf wire type ${wire}`);
    const field = schema[key >> 3];
    if (!field) continue;
    const [name, type] = field;
    if (type === 'string') out[name] = raw.toString('utf8');
    else if (type === 'int') out[name] = Number(BigInt.asIntN(64, raw));
    else if (type === 'bool' || type === 'bool_default') out[name] = raw !== 0n;
    else if (type === 'visibility') out[name] = VISIBILITY[Number(raw)] ?? `unknown:${raw}`;
    else if (typeof type === 'function') out[name] = type(raw);
    else out[name] = decode(raw, type);
  }
  return out;
}

const POLICIES = {
  1: ['pen_name', 'visibility'], 2: ['avatar', 'visibility'], 3: ['bio', 'visibility'],
  4: ['date_of_birth', 'visibility'], 5: ['followers_list', 'visibility'],
  6: ['followers_count', 'visibility'], 7: ['following_list', 'visibility'],
  8: ['following_count', 'visibility'],
};

export const SCHEMAS = {
  // vink.product.profile.v1.SaveProfileRequest; `bio_clear` is JSON `bio: null`.
  saveProfile: {
    1: ['principal_id', 'string'], 2: ['expected_version', 'int'], 3: ['pen_name', 'string'],
    4: ['bio', 'string'], 5: ['bio', () => null], 6: ['following_visibility', 'visibility'],
    7: ['policies', POLICIES], 8: ['confirmed_public_field', 'string'],
  },
  // vink.product.publication.v1.FileAppealRequest
  fileAppeal: { 1: ['expected_decision_version', 'int'], 2: ['author_reason', 'string'] },
  // vink.product.notifications.v1.SnapshotCommandRequest
  snapshotCommand: { 1: ['command_key', 'string'], 2: ['up_to_snapshot', 'string'] },
  // vink.product.notifications.v1.ReadCommandRequest
  readCommand: { 1: ['command_key', 'string'], 2: ['group_id', 'string'], 3: ['observed_group_version', 'int'] },
  // vink.product.writing.v1.CreateDraftRequest (#889)
  createDraft: { 4: ['expected_author', 'string'], 2: ['work_id', 'string'], 3: ['document', { 1: ['format', 'string'], 2: ['source', 'string'] }] },
  // vink.product.writing.v1.SaveDraftRequest (#889)
  saveDraft: {
    1: ['expected_version', 'int'], 2: ['title', 'string'],
    3: ['document', { 1: ['format', 'string'], 2: ['source', 'string'] }],
  },
  // vink.product.writing.v1.ReserveDraftImageRequest (#1219)
  reserveImage: { 1: ['command_key', 'string'], 2: ['mime', 'string'], 3: ['bytes', 'int'], 4: ['sha256', 'string'] },
  // vink.product.discovery.v1.RecordWorkViewRequest (#890)
  recordWorkView: { 1: ['event_id', 'string'] },
  // vink.product.discussion.v1.SubmitCommentRequest (#890)
  submitComment: {
    1: ['target_id', 'string'], 2: ['body_format', 'string'],
    3: ['body', 'string'], 4: ['command_key', 'string'],
  },
  // vink.product.endorsement.v1.WorkEndorsementRequest (#890)
  workEndorsement: {
    1: ['command_key', 'string'], 2: ['expected_order', 'int'],
    3: ['endorsed', 'bool'], 4: ['revision_id', 'string'],
  },
  // vink.product.endorsement.v1.CommentEndorsementRequest (#890)
  commentEndorsement: {
    1: ['command_key', 'string'], 2: ['expected_order', 'int'], 3: ['endorsed', 'bool'],
  },
  // vink.product.endorsement.v1.EndorsementWrite (#890)
  endorsementWrite: {
    1: ['work_id', 'string'], 2: ['revision_id', 'string'], 3: ['comment_id', 'string'],
    4: ['outcome', 'string'],
    5: ['endorsement', { 1: ['selected', 'bool_default'], 2: ['version', 'int'], 3: ['order', 'int'] }],
    6: ['committed', { 1: ['selected', 'bool_default'], 2: ['version', 'int'], 3: ['order', 'int'] }],
    7: ['summary', { 1: ['status', 'string'], 2: ['count', 'int'] }],
  },
};

// The raw body bytes, whichever carrier the request used.
export const requestBytes = request => bytes(request);

// The JSON-shaped body of a request, decoded with `schema` when it travelled as Protobuf.
export function requestBody(request, schema) {
  const raw = bytes(request);
  if (raw === null || raw.length === 0) return isProtobuf(request) ? {} : null;
  return isProtobuf(request) ? decode(raw, schema) : JSON.parse(raw.toString('utf8'));
}

// Decodes a CDP Fetch.getResponseBody payload according to response Content-Type headers.
export function responseBody(responseHeaders, body, base64Encoded, schema) {
  const ct = (responseHeaders ?? [])
    .find(h => String(h.name ?? '').toLowerCase() === 'content-type')?.value ?? '';
  const raw = base64Encoded ? Buffer.from(body, 'base64') : Buffer.from(body, 'utf8');
  return String(ct).toLowerCase().startsWith('application/protobuf')
    ? decode(raw, schema)
    : JSON.parse(raw.toString('utf8'));
}
