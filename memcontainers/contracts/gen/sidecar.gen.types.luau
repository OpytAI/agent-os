-- @generated from contracts/sidecar.kdl by //contracts/codegen:projector — do not edit.
--!strict

export type SidecarString = {
  value: string,
}

export type SidecarStrings = {
  items: { SidecarString },
}

export type SidecarGrant = {
  name: string,
  kind: string,
  version: number,
  contract_digest: string,
  guest: boolean,
  max_instances: number,
  fork_policy: number,
  config: string,
  durability: number?,
  suspend: boolean?,
}

export type SidecarCapability = {
  kind: string,
  version: number,
  contract_digest: string,
  placements: SidecarStrings,
  fork_policy: number,
  max_instances_per_vm: number,
  durable: boolean?,
  suspend: boolean?,
}

export type SidecarInstance = {
  id: string,
  grant: string,
  kind: string,
  generation: number,
  state: number,
  created_at_ms: number,
  expires_at_ms: number,
  metadata: string,
}

export type SidecarInstances = {
  items: { SidecarInstance },
}

export type SidecarCreate = {
  grant: string,
  kind: string,
  body: string,
  idempotency_key: string,
  timeout_ms: number,
}

export type SidecarCall = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
  operation: string,
  body: string,
  idempotency_key: string?,
  timeout_ms: number,
}

export type SidecarError = {
  code: string,
  message: string,
  retryable: boolean,
  details: string?,
}

export type SidecarResult = {
  ok: boolean,
  body: string,
  error: SidecarError?,
}

export type SidecarWarning = {
  code: string,
  message: string,
  kind: string?,
  grant: string?,
  id: string?,
}

export type SidecarDelete = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
}

export type SidecarGet = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
}

export type SidecarList = {
  grant: string,
  kind: string,
}

export type SidecarSuspend = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
}

export type SidecarResume = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
}

export type SidecarLeaseAcquire = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
  holder: string,
  ttl_ms: number,
}

export type SidecarLeaseRelease = {
  id: string,
  generation: number,
  grant: string,
  kind: string,
  holder: string,
}

return {}
