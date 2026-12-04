"""Compare command re-execution from the same ordinary saved-game boundary.

This is audited envelope equivalence, never byte-exact replay. The caller must
supply full chronological ``authoritative_records`` and the evidence surfaces it
wants compared. Every supplied field is compared, including unknown fields. Only
new journal EntryId UUIDs, receipt request UUIDs, advancement session-stream
UUIDs at the two reviewed paths, and the explicitly typed references below are mapped.
Saved privacy salts, branches, public opaque handles, all other request-ID
locations, diagnostic segment IDs, gameplay, RNG, costs, progression, and event
order remain strict.

``initial_history_sequence`` defaults to zero (the route campaign's initial save
has no accepted commands). If supplied, its accepted prefix is compared exactly,
including EntryIds. Source-free restoration of already accepted history should
use the existing exact comparator, not this new-command equivalence helper.
No input is modified, no field is omitted, and the full mapping is returned.
"""
import copy
from uuid import RFC_4122, UUID


_ADMISSION_TYPES = ('intention_started', 'intention_failed', 'intention_continued',
                    'intention_continuation_failed', 'intention_changed')

# A guard is (ancestor path relative to root, discriminant, permitted values).
# Wildcard indexes in guards are substituted from the matched concrete path.
_RULES = (
    ('/authoritative_records/*/entry/content/admission', False,
     (('/authoritative_records/*/entry/content', 'type', _ADMISSION_TYPES),)),
    ('/authoritative_records/*/entry/content/journey', False,
     (('/authoritative_records/*/entry/content', 'type', ('travel_intention_admitted',)),)),
    ('/authoritative_records/*/entry/content/anchor/id', False,
     (('/authoritative_records/*/entry/content', 'type', ('annotation',)),
      ('/authoritative_records/*/entry/content/anchor', 'type', ('entry',)))),
    ('/authoritative_records/*/receipt/command/admission', False,
     (('/authoritative_records/*/receipt/command', 'type', ('resume_intention', 'cancel_intention')),)),
    ('/authoritative_records/*/receipt/command/anchor/id', False,
     (('/authoritative_records/*/receipt/command', 'type', ('annotate',)),
      ('/authoritative_records/*/receipt/command/anchor', 'type', ('entry',)))),
    ('/history/*/id', False, ()),
    ('/history/*/content/anchor/id', False,
     (('/history/*/content', 'type', ('annotation',)),
      ('/history/*/content/anchor', 'type', ('entry',)))),
    ('/commands/*/command/request/before', True,
     (('/commands/*/command', 'type', ('request',)),
      ('/commands/*/command/request', 'type', ('history', 'history_branch')))),
    ('/commands/*/command/request/command/anchor/id', False,
     (('/commands/*/command', 'type', ('request',)),
      ('/commands/*/command/request', 'type', ('command',)),
      ('/commands/*/command/request/command', 'type', ('annotate',)),
      ('/commands/*/command/request/command/anchor', 'type', ('entry',)))),
    ('/authoritative_anchor/entry_id', True, ()),
    ('/flows/entry_id', True, ()),
)

_STREAM_ACTIONS = ('choose_growth_source', 'purchase', 'respec')
_STREAM_RULES = (
    ('/authoritative_records/*/entry/content/action/basis/stream',
     (('/authoritative_records/*/entry/content', 'type',
       ('intention_admitted', 'intention_started', 'intention_continued', 'action')),
      ('/authoritative_records/*/entry/content/action', 'type', _STREAM_ACTIONS))),
    ('/authoritative_records/*/receipt/command/action/basis/stream',
     (('/authoritative_records/*/receipt/command', 'type', ('admit_intention', 'act')),
      ('/authoritative_records/*/receipt/command/action', 'type', _STREAM_ACTIONS))),
)

NORMALIZATION_SCHEMA = {
    'version': 3,
    'comparison': 'audited-new-command-envelope-equivalence',
    'preconditions': [
        'Both executions start from the same ordinary save, with the same privacy salt and branch.',
        'authoritative_records contains every durable record in chronological sequence order.',
        'initial_history_sequence is the shared accepted prefix length; omitted means zero.',
        'The caller retains both raw artifacts and discloses any evidence-surface selection.',
        'Advancement stream reuse topology matches; reconnects do not authorize splitting an identity.',
    ],
    'definition': {
        'path': '/authoritative_records/*/entry/id',
        'identity': 'canonical lowercase UUID v8 derived from the save entry key and record position',
        'alignment': 'chronological record ordinal, never content sorting or best-fit matching',
        'prefix': 'accepted records through initial_history_sequence remain exact',
        'source': 'crates/server/src/entry_ids.rs: EntryKeys::id; crates/server/src/journal.rs: JournalEntry',
    },
    'rules': [
        {'path': path, 'nullable': nullable,
         'guards': [{'path': ancestor, 'field': field, 'values': list(values)}
                    for ancestor, field, values in guards]}
        for path, nullable, guards in _RULES
    ],
    'request_id_definition': {
        'path': '/authoritative_records/*/receipt/request_id',
        'identity': 'canonical lowercase UUID v4 only; other request labels remain exact',
        'alignment': 'first chronological occurrence of the (user, request_id) pair',
        'reuse': 'all occurrences of that exact pair use its first canonical identity',
        'prefix': 'request identities first seen in the accepted prefix remain exact',
        'references': ['/authoritative_records/*/receipt/request_id'],
        'sources': [
            'crates/client-common/src/connection.rs: Connection::send_request generates UUID v4',
            'crates/server/src/command_request.rs: Engine::resolve_receipt',
            'crates/server/src/engine.rs: retry_matching validates actor, branch and full command',
        ],
    },
    'advancement_stream_definition': {
        'identity': 'canonical lowercase UUID v4 only; other stream labels remain exact',
        'alignment': 'first chronological entry action occurrence, preserving global UUID reuse',
        'references': 'receipt action stream must resolve to the same journal action stream identity',
        'prefix': 'stream identities first seen in the accepted prefix remain exact',
        'strict_basis_fields': ['actor', 'branch', 'reset', 'build_epoch'],
        'paths': [{'path': path, 'guards': [
            {'path': ancestor, 'field': field, 'values': list(values)}
            for ancestor, field, values in guards]} for path, guards in _STREAM_RULES],
        'sources': [
            'crates/server/src/session.rs: Attach generates StreamId UUID v4',
            'crates/server/src/advancement_query.rs: advancement_basis and check_advancement_basis',
            'crates/server/src/advancement_adapter.rs: basis preserves typed stream operands',
            'crates/server/src/save_advancement.rs: Basis persistence preserves every basis field',
            'crates/server/src/advancement_session_tests.rs: changed stream conflicts with same request ID',
        ],
    },
    'reference_sources': [
        'crates/server/src/journal.rs: JournalContent and Command',
        'crates/protocol/src/wire/history.rs: HistoryEntry and Anchor',
        'crates/protocol/src/wire/envelope.rs: Request',
        'scripts/rogue_earned_route_process.py: read_authoritative_evidence',
        'scripts/survival_diagnostics.py: ANCHOR_KEYS and validate_records result',
    ],
    'strict': 'Every other supplied value, field, subtree, scalar type and array order is exact.',
    'excluded_normalizations': [
        'request_id or stream at any other path', 'diagnostic segment identity or count', 'branch or lineage',
        'privacy salt', 'opaque actor/item/intention/region handles', 'RNG',
        'gameplay IDs/results/costs/progression', 'unknown UUID-valued fields',
    ],
}


def _pointer(path):
    return '/' + '/'.join(str(part).replace('~', '~0').replace('/', '~1') for part in path)


def _lookup(value, path):
    for part in path:
        value = value[part]
    return value


def _locations(value, pattern, path=()):
    if not pattern:
        yield path, value
    elif pattern[0] == '*':
        if isinstance(value, list):
            for index, item in enumerate(value):
                yield from _locations(item, pattern[1:], (*path, index))
    elif isinstance(value, dict) and pattern[0] in value:
        yield from _locations(value[pattern[0]], pattern[1:], (*path, pattern[0]))


def _guarded(root, path, guards):
    for ancestor, field, values in guards:
        parts = ancestor.strip('/').split('/')
        concrete = tuple(path[index] if part == '*' else part for index, part in enumerate(parts))
        value = _lookup(root, concrete)
        if not isinstance(value, dict) or value.get(field) not in values:
            return False
    return True


def _canonical_uuid(value, version):
    if not isinstance(value, str):
        return False
    try:
        parsed = UUID(value)
    except (ValueError, AttributeError):
        return False
    return parsed.version == version and parsed.variant == RFC_4122 and str(parsed) == value


def _uuid4(value):
    return _canonical_uuid(value, 4)


def _entry_id(value):
    """Journal entry IDs are version 8 UUIDs derived from the save's entry keys."""
    return _canonical_uuid(value, 8)


def _error(differences, side, path, kind, value, message):
    differences.append({'kind': kind, 'side': side, 'path': _pointer(path),
                        'value': copy.deepcopy(value), 'message': message})


def _normalize(raw, side, differences):
    normalized = copy.deepcopy(raw)
    records = raw.get('authoritative_records') if isinstance(raw, dict) else None
    if not isinstance(records, list):
        _error(differences, side, ('authoritative_records',), 'invalid_record_sequence', records,
               'A full chronological authoritative_records list is required.')
        return normalized, []
    prefix = raw.get('initial_history_sequence', 0)
    if type(prefix) is not int or not 0 <= prefix <= len(records):
        _error(differences, side, ('initial_history_sequence',), 'invalid_initial_boundary', prefix,
               'The accepted prefix must be an integer within the full record sequence.')
        return normalized, []
    identities, mappings = {}, []
    for index, record in enumerate(records):
        path = ('authoritative_records', index, 'entry', 'id')
        identity = (record.get('entry', {}).get('id') if isinstance(record, dict)
                    and isinstance(record.get('entry'), dict) else None)
        if not _entry_id(identity):
            _error(differences, side, path, 'invalid_entry_id', identity,
                   'Only canonical UUID v8 journal EntryIds are eligible for mapping.')
            continue
        if identity in identities:
            _error(differences, side, path, 'duplicate_entry_id', identity,
                   'A journal EntryId cannot define more than one record.')
            continue
        canonical = identity if index < prefix else f'entry:{index + 1}'
        row = {'kind': 'entry_id', 'sequence': index + 1, 'canonical': canonical, 'raw': identity,
               'definition_path': _pointer(path), 'reference_paths': [], 'retained_prefix': index < prefix}
        identities[identity] = row
        if index >= prefix:
            normalized['authoritative_records'][index]['entry']['id'] = canonical
            mappings.append(row)
    for pattern, nullable, guards in _RULES:
        for path, identity in _locations(raw, pattern.strip('/').split('/')):
            if path[0] == 'authoritative_records' and path[1] < prefix:
                continue
            if not _guarded(raw, path, guards) or (identity is None and nullable):
                continue
            if not isinstance(identity, str) or identity not in identities:
                _error(differences, side, path, 'unresolved_entry_reference', identity,
                       'An audited EntryId reference must name an entry in the full journal.')
                continue
            row = identities[identity]
            row['reference_paths'].append(_pointer(path))
            _lookup(normalized, path[:-1])[path[-1]] = row['canonical']
    mappings.extend(_normalize_requests(raw, normalized, prefix))
    mappings.extend(_normalize_streams(raw, normalized, prefix, side, differences))
    return normalized, mappings


def _normalize_requests(raw, normalized, prefix):
    identities, mappings = {}, []
    for path, identity in _locations(raw, ('authoritative_records', '*', 'receipt', 'request_id')):
        if not _uuid4(identity):
            continue
        receipt = _lookup(raw, path[:-1])
        # user is part of the server retry key; its value is still compared exactly.
        user = receipt.get('user')
        if not isinstance(user, str):
            continue
        key, sequence = (user, identity), path[1] + 1
        if key not in identities:
            retained = sequence <= prefix
            row = {'kind': 'request_id', 'sequence': sequence, 'raw': identity, 'user': user,
                   'canonical': identity if retained else f'request:{sequence}',
                   'definition_path': _pointer(path), 'reference_paths': []}
            identities[key] = row
            if not retained:
                mappings.append(row)
        row = identities[key]
        row['reference_paths'].append(_pointer(path))
        _lookup(normalized, path[:-1])[path[-1]] = row['canonical']
    return mappings


def _normalize_streams(raw, normalized, prefix, side, differences):
    identities, mappings = {}, []
    definition, guards = _STREAM_RULES[0]
    for path, identity in _locations(raw, definition.strip('/').split('/')):
        if not _guarded(raw, path, guards) or not _uuid4(identity):
            continue
        if identity not in identities:
            sequence = path[1] + 1
            retained = sequence <= prefix
            row = {'kind': 'advancement_stream', 'sequence': sequence, 'raw': identity,
                   'canonical': identity if retained else f'stream:{sequence}',
                   'definition_path': _pointer(path), 'reference_paths': []}
            identities[identity] = row
            if not retained:
                mappings.append(row)
    for pattern, guards in _STREAM_RULES:
        for path, identity in _locations(raw, pattern.strip('/').split('/')):
            if path[1] < prefix:
                continue
            if not _guarded(raw, path, guards) or not _uuid4(identity):
                continue
            if identity not in identities:
                _error(differences, side, path, 'unresolved_stream_reference', identity,
                       'A receipt stream must resolve to an audited journal action stream.')
                continue
            row = identities[identity]
            row['reference_paths'].append(_pointer(path))
            _lookup(normalized, path[:-1])[path[-1]] = row['canonical']
    return mappings


def _differences(left, right, path=()):
    if type(left) is not type(right):
        yield {'kind': 'type_mismatch', 'path': _pointer(path), 'left': copy.deepcopy(left),
               'right': copy.deepcopy(right)}
    elif isinstance(left, dict):
        for key in sorted(set(left) | set(right)):
            if key not in left or key not in right:
                yield {'kind': 'missing_field', 'path': _pointer((*path, key)),
                       'left_present': key in left, 'right_present': key in right,
                       'left': copy.deepcopy(left.get(key)), 'right': copy.deepcopy(right.get(key))}
            else:
                yield from _differences(left[key], right[key], (*path, key))
    elif isinstance(left, list):
        if len(left) != len(right):
            yield {'kind': 'length_mismatch', 'path': _pointer(path),
                   'left': len(left), 'right': len(right)}
        for index, (first, second) in enumerate(zip(left, right)):
            yield from _differences(first, second, (*path, index))
        for index in range(min(len(left), len(right)), max(len(left), len(right))):
            yield {'kind': 'missing_element', 'path': _pointer((*path, index)),
                   'left_present': index < len(left), 'right_present': index < len(right),
                   'left': copy.deepcopy(left[index]) if index < len(left) else None,
                   'right': copy.deepcopy(right[index]) if index < len(right) else None}
    elif left != right:
        yield {'kind': 'value_mismatch', 'path': _pointer(path),
               'left': copy.deepcopy(left), 'right': copy.deepcopy(right)}


def compare_execution(left, right):
    """Return complete differences plus the closed normalization schema and map.

    ``equal`` means all supplied artifacts match under the audited exception and
    all encountered audited definitions/references validate. ``raw_equal`` means
    structural JSON equality before mapping, including numeric/scalar types;
    neither result makes a claim about serialization bytes.
    """
    differences = []
    first, left_map = _normalize(left, 'left', differences)
    second, right_map = _normalize(right, 'right', differences)
    differences.extend(_differences(first, second))
    by_left = {(row['kind'], row['sequence']): row for row in left_map}
    by_right = {(row['kind'], row['sequence']): row for row in right_map}
    mapping = []
    for key in sorted(set(by_left) | set(by_right)):
        kind, sequence = key
        a, b = by_left.get(key), by_right.get(key)
        row = {
            'kind': kind, 'sequence': sequence, 'canonical': (a or b)['canonical'],
            'left': a['raw'] if a else None, 'right': b['raw'] if b else None,
            'definition_path': (a or b)['definition_path'],
            'left_reference_paths': a['reference_paths'] if a else [],
            'right_reference_paths': b['reference_paths'] if b else [],
        }
        if kind == 'request_id':
            row.update(left_user=a['user'] if a else None, right_user=b['user'] if b else None)
        mapping.append(row)
    return {'equal': not differences, 'raw_equal': not any(_differences(left, right)),
            'comparison': NORMALIZATION_SCHEMA['comparison'], 'differences': differences,
            'normalization_schema': copy.deepcopy(NORMALIZATION_SCHEMA), 'mapping': mapping}
