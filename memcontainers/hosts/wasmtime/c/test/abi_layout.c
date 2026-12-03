#include "mc_host.h"

#include <stddef.h>

#define CHECK_LAYOUT(type_, name_)                                                                 \
    _Static_assert(sizeof(type_) == MC_HOST_LAYOUT_##name_##_SIZE, #type_ " size");                \
    _Static_assert(_Alignof(type_) == MC_HOST_LAYOUT_##name_##_ALIGN, #type_ " align")
#define CHECK_FIELD(type_, name_, field_, constant_)                                               \
    _Static_assert(offsetof(type_, field_) == MC_HOST_LAYOUT_##name_##_##constant_##_OFFSET,       \
                   #type_ "." #field_ " offset")

CHECK_LAYOUT(mc_host_header_v1, HEADER);
CHECK_FIELD(mc_host_header_v1, HEADER, size, SIZE);
CHECK_FIELD(mc_host_header_v1, HEADER, version, VERSION);
CHECK_FIELD(mc_host_header_v1, HEADER, flags, FLAGS);

CHECK_LAYOUT(mc_host_buffer_v1, BUFFER);
CHECK_FIELD(mc_host_buffer_v1, BUFFER, data, DATA);
CHECK_FIELD(mc_host_buffer_v1, BUFFER, capacity, CAPACITY);
CHECK_FIELD(mc_host_buffer_v1, BUFFER, required, REQUIRED);

CHECK_LAYOUT(mc_host_error_v1, ERROR);
CHECK_FIELD(mc_host_error_v1, ERROR, header, HEADER);
CHECK_FIELD(mc_host_error_v1, ERROR, domain, DOMAIN);
CHECK_FIELD(mc_host_error_v1, ERROR, code, CODE);
CHECK_FIELD(mc_host_error_v1, ERROR, retryable, RETRYABLE);
CHECK_FIELD(mc_host_error_v1, ERROR, reserved, RESERVED);
CHECK_FIELD(mc_host_error_v1, ERROR, message, MESSAGE);
CHECK_FIELD(mc_host_error_v1, ERROR, operation_id, OPERATION_ID);

CHECK_LAYOUT(mc_host_runtime_options_v1, RUNTIME_OPTIONS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, header, HEADER);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_vms, MAX_VMS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_drive_ticks, MAX_DRIVE_TICKS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_output_bytes, MAX_OUTPUT_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_output_records, MAX_OUTPUT_RECORDS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_snapshot_bytes, MAX_SNAPSHOT_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_snapshot_total_bytes,
            MAX_SNAPSHOT_TOTAL_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_operations_per_vm,
            MAX_OPERATIONS_PER_VM);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_effect_events, MAX_EFFECT_EVENTS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_effect_bytes, MAX_EFFECT_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_effect_response_bytes,
            MAX_EFFECT_RESPONSE_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_ws_sockets, MAX_WS_SOCKETS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_ws_incoming_bytes,
            MAX_WS_INCOMING_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, wake, WAKE);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, wake_user_data, WAKE_USER_DATA);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_kernels, MAX_KERNELS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_kernel_bytes, MAX_KERNEL_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_compiled_modules,
            MAX_COMPILED_MODULES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_image_bytes, MAX_IMAGE_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_snapshot_handles,
            MAX_SNAPSHOT_HANDLES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, reserved_resource_options,
            RESERVED_RESOURCE_OPTIONS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_operation_result_bytes,
            MAX_OPERATION_RESULT_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, reserved_result_options,
            RESERVED_RESULT_OPTIONS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_message_bytes, MAX_MESSAGE_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, reserved_message_options,
            RESERVED_MESSAGE_OPTIONS);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_effect_event_bytes,
            MAX_EFFECT_EVENT_BYTES);
CHECK_FIELD(mc_host_runtime_options_v1, RUNTIME_OPTIONS, max_effect_single_response_bytes,
            MAX_EFFECT_SINGLE_RESPONSE_BYTES);

CHECK_LAYOUT(mc_host_library_info_v1, LIBRARY_INFO);
CHECK_FIELD(mc_host_library_info_v1, LIBRARY_INFO, header, HEADER);
CHECK_FIELD(mc_host_library_info_v1, LIBRARY_INFO, abi_major, ABI_MAJOR);
CHECK_FIELD(mc_host_library_info_v1, LIBRARY_INFO, abi_minor, ABI_MINOR);
CHECK_FIELD(mc_host_library_info_v1, LIBRARY_INFO, implementation_table_size,
            IMPLEMENTATION_TABLE_SIZE);
CHECK_FIELD(mc_host_library_info_v1, LIBRARY_INFO, feature_bits, FEATURE_BITS);

CHECK_LAYOUT(mc_host_api_v1, API);
CHECK_FIELD(mc_host_api_v1, API, header, HEADER);
CHECK_FIELD(mc_host_api_v1, API, abi_major, ABI_MAJOR);
CHECK_FIELD(mc_host_api_v1, API, abi_minor, ABI_MINOR);
CHECK_FIELD(mc_host_api_v1, API, implementation_table_size, IMPLEMENTATION_TABLE_SIZE);
CHECK_FIELD(mc_host_api_v1, API, feature_bits, FEATURE_BITS);
CHECK_FIELD(mc_host_api_v1, API, runtime_create, RUNTIME_CREATE);
CHECK_FIELD(mc_host_api_v1, API, runtime_close, RUNTIME_CLOSE);
CHECK_FIELD(mc_host_api_v1, API, library_info, LIBRARY_INFO);
CHECK_FIELD(mc_host_api_v1, API, get_interface, GET_INTERFACE);
CHECK_LAYOUT(mc_host_bytes_v1, BYTES);
CHECK_FIELD(mc_host_bytes_v1, BYTES, data, DATA);
CHECK_FIELD(mc_host_bytes_v1, BYTES, len, LEN);

CHECK_LAYOUT(mc_host_kernel_info_v1, KERNEL_INFO);
CHECK_FIELD(mc_host_kernel_info_v1, KERNEL_INFO, header, HEADER);
CHECK_FIELD(mc_host_kernel_info_v1, KERNEL_INFO, digest, DIGEST);

CHECK_LAYOUT(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, header, HEADER);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, layers, LAYERS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, layer_count, LAYER_COUNT);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, contract_tier, CONTRACT_TIER);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, contract_budget_mib,
            CONTRACT_BUDGET_MIB);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, contract_fuel, CONTRACT_FUEL);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, requested_workers, REQUESTED_WORKERS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, flags, FLAGS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, terminal_cols, TERMINAL_COLS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, terminal_rows, TERMINAL_ROWS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, wall_ms, WALL_MS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, monotonic_ms, MONOTONIC_MS);
CHECK_FIELD(mc_host_vm_create_options_v1, VM_CREATE_OPTIONS, entropy_seed, ENTROPY_SEED);

CHECK_LAYOUT(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, header, HEADER);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, snapshot, SNAPSHOT);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, baseline, BASELINE);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, mode, MODE);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, flags, FLAGS);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, wall_ms, WALL_MS);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, monotonic_ms, MONOTONIC_MS);
CHECK_FIELD(mc_host_vm_restore_options_v1, VM_RESTORE_OPTIONS, entropy_seed, ENTROPY_SEED);

CHECK_LAYOUT(mc_host_drive_options_v1, DRIVE_OPTIONS);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, header, HEADER);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, max_ticks, MAX_TICKS);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, flags, FLAGS);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, stop_mask, STOP_MASK);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, wall_ms, WALL_MS);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, monotonic_ms, MONOTONIC_MS);
CHECK_FIELD(mc_host_drive_options_v1, DRIVE_OPTIONS, entropy_seed, ENTROPY_SEED);

CHECK_LAYOUT(mc_host_vm_status_v1, VM_STATUS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, header, HEADER);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, state, STATE);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, last_tick, LAST_TICK);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, flags, FLAGS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, exit_code, EXIT_CODE);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, output_records, OUTPUT_RECORDS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, output_bytes, OUTPUT_BYTES);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, output_dropped_bytes, OUTPUT_DROPPED_BYTES);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, inflight_egress, INFLIGHT_EGRESS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, pending_commits, PENDING_COMMITS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, workers, WORKERS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, active_effects, ACTIVE_EFFECTS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, monotonic_ms, MONOTONIC_MS);
CHECK_FIELD(mc_host_vm_status_v1, VM_STATUS, ticks, TICKS);

CHECK_LAYOUT(mc_host_drive_result_v1, DRIVE_RESULT);
CHECK_FIELD(mc_host_drive_result_v1, DRIVE_RESULT, header, HEADER);
CHECK_FIELD(mc_host_drive_result_v1, DRIVE_RESULT, ticks, TICKS);
CHECK_FIELD(mc_host_drive_result_v1, DRIVE_RESULT, stop_reason, STOP_REASON);
CHECK_FIELD(mc_host_drive_result_v1, DRIVE_RESULT, status, STATUS);

CHECK_LAYOUT(mc_host_vm_api_v1, VM_API);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, header, HEADER);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, kernel_load, KERNEL_LOAD);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, kernel_close, KERNEL_CLOSE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_create, VM_CREATE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_restore, VM_RESTORE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_status, VM_STATUS);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_drive, VM_DRIVE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_close, VM_CLOSE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_cancel_and_close, VM_CANCEL_AND_CLOSE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, terminal_input, TERMINAL_INPUT);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, terminal_resize, TERMINAL_RESIZE);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_restore_attached, VM_RESTORE_ATTACHED);
CHECK_FIELD(mc_host_vm_api_v1, VM_API, vm_fork, VM_FORK);
CHECK_LAYOUT(mc_host_output_record_v1, OUTPUT_RECORD);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, header, HEADER);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, kind, KIND);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, channel, CHANNEL);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, sequence, SEQUENCE);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, byte_offset, BYTE_OFFSET);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, length, LENGTH);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, first_lost_sequence, FIRST_LOST_SEQUENCE);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, last_lost_sequence, LAST_LOST_SEQUENCE);
CHECK_FIELD(mc_host_output_record_v1, OUTPUT_RECORD, byte_end, BYTE_END);

CHECK_LAYOUT(mc_host_output_stats_v1, OUTPUT_STATS);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, header, HEADER);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, records, RECORDS);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, retained_bytes, RETAINED_BYTES);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, dropped_bytes, DROPPED_BYTES);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, leased_records, LEASED_RECORDS);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, flags, FLAGS);
CHECK_FIELD(mc_host_output_stats_v1, OUTPUT_STATS, reserved, RESERVED);

CHECK_LAYOUT(mc_host_output_api_v1, OUTPUT_API);
CHECK_FIELD(mc_host_output_api_v1, OUTPUT_API, header, HEADER);
CHECK_FIELD(mc_host_output_api_v1, OUTPUT_API, next, NEXT);
CHECK_FIELD(mc_host_output_api_v1, OUTPUT_API, read, READ);
CHECK_FIELD(mc_host_output_api_v1, OUTPUT_API, ack, ACK);
CHECK_FIELD(mc_host_output_api_v1, OUTPUT_API, release, RELEASE);
CHECK_FIELD(mc_host_output_api_v1, OUTPUT_API, stats, STATS);
CHECK_LAYOUT(mc_host_snapshot_begin_options_v1, SNAPSHOT_BEGIN_OPTIONS);
CHECK_FIELD(mc_host_snapshot_begin_options_v1, SNAPSHOT_BEGIN_OPTIONS, header, HEADER);
CHECK_FIELD(mc_host_snapshot_begin_options_v1, SNAPSHOT_BEGIN_OPTIONS, mode, MODE);
CHECK_FIELD(mc_host_snapshot_begin_options_v1, SNAPSHOT_BEGIN_OPTIONS, reserved, RESERVED);
CHECK_FIELD(mc_host_snapshot_begin_options_v1, SNAPSHOT_BEGIN_OPTIONS, baseline, BASELINE);

CHECK_LAYOUT(mc_host_snapshot_info_v1, SNAPSHOT_INFO);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, header, HEADER);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, kind, KIND);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, mcsn_version, MCSN_VERSION);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, kernel_digest, KERNEL_DIGEST);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, baseline_id, BASELINE_ID);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, content_digest, CONTENT_DIGEST);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, length, LENGTH);
CHECK_FIELD(mc_host_snapshot_info_v1, SNAPSHOT_INFO, memory_len, MEMORY_LEN);

CHECK_LAYOUT(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, header, HEADER);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, inflight_egress, INFLIGHT_EGRESS);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, pending_commits, PENDING_COMMITS);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, pending_operations,
            PENDING_OPERATIONS);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, pending_effects, PENDING_EFFECTS);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, pending_transactions,
            PENDING_TRANSACTIONS);
CHECK_FIELD(mc_host_snapshot_readiness_v1, SNAPSHOT_READINESS, reserved, RESERVED);

CHECK_LAYOUT(mc_host_snapshot_api_v1, SNAPSHOT_API);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, header, HEADER);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, baseline_import, BASELINE_IMPORT);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, baseline_close, BASELINE_CLOSE);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, begin, BEGIN);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, read, READ);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, finish, FINISH);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, cancel, CANCEL);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, inspect, INSPECT);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, readiness, READINESS);
CHECK_FIELD(mc_host_snapshot_api_v1, SNAPSHOT_API, attachment_manifest, ATTACHMENT_MANIFEST);
CHECK_LAYOUT(mc_host_operation_status_v1, OPERATION_STATUS);
CHECK_FIELD(mc_host_operation_status_v1, OPERATION_STATUS, header, HEADER);
CHECK_FIELD(mc_host_operation_status_v1, OPERATION_STATUS, kind, KIND);
CHECK_FIELD(mc_host_operation_status_v1, OPERATION_STATUS, state, STATE);
CHECK_FIELD(mc_host_operation_status_v1, OPERATION_STATUS, error, ERROR);
CHECK_FIELD(mc_host_operation_status_v1, OPERATION_STATUS, reserved, RESERVED);
CHECK_FIELD(mc_host_operation_status_v1, OPERATION_STATUS, result_length, RESULT_LENGTH);

CHECK_LAYOUT(mc_host_operation_api_v1, OPERATION_API);

CHECK_LAYOUT(mc_host_attachment_api_v1, ATTACHMENT_API);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, header, HEADER);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, plan_create, PLAN_CREATE);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, plan_add, PLAN_ADD);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, plan_seal, PLAN_SEAL);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, plan_close, PLAN_CLOSE);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, vm_attach_update, VM_ATTACH_UPDATE);
CHECK_FIELD(mc_host_attachment_api_v1, ATTACHMENT_API, vm_attachment_manifest,
            VM_ATTACHMENT_MANIFEST);

CHECK_LAYOUT(mc_host_effect_info_v1, EFFECT_INFO);
CHECK_FIELD(mc_host_effect_info_v1, EFFECT_INFO, header, HEADER);
CHECK_FIELD(mc_host_effect_info_v1, EFFECT_INFO, kind, KIND);
CHECK_FIELD(mc_host_effect_info_v1, EFFECT_INFO, reserved, RESERVED);
CHECK_FIELD(mc_host_effect_info_v1, EFFECT_INFO, length, LENGTH);

CHECK_LAYOUT(mc_host_effect_stats_v1, EFFECT_STATS);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, header, HEADER);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, queued_events, QUEUED_EVENTS);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, leased_events, LEASED_EVENTS);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, queued_bytes, QUEUED_BYTES);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, response_bytes, RESPONSE_BYTES);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, refused_host_call, REFUSED_HOST_CALL);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, refused_persist, REFUSED_PERSIST);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, refused_http, REFUSED_HTTP);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, refused_ws, REFUSED_WS);
CHECK_FIELD(mc_host_effect_stats_v1, EFFECT_STATS, refused_approval, REFUSED_APPROVAL);

CHECK_LAYOUT(mc_host_effect_api_v1, EFFECT_API);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, header, HEADER);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, next, NEXT);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, read, READ);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, release, RELEASE);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, respond, RESPOND);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, ack, ACK);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, info, INFO);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, cancel, CANCEL);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, stats, STATS);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, transcript_next, TRANSCRIPT_NEXT);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, transcript_ack, TRANSCRIPT_ACK);
CHECK_FIELD(mc_host_effect_api_v1, EFFECT_API, transcript_replay, TRANSCRIPT_REPLAY);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, header, HEADER);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, start, START);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, poll, POLL);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, result, RESULT);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, peek, PEEK);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, cancel, CANCEL);
CHECK_FIELD(mc_host_operation_api_v1, OPERATION_API, close, CLOSE);

int main(void) { return 0; }
