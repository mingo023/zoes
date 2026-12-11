import { Schema } from "effect";

/** The Boat account and machine verbs, for owner conns only. */
export const CAP_BOAT = "boat.v1";

/** An error code: Boat refused the key. */
export const CODE_BOAT_KEY = "boat_key";
/** An error code: the verb needs a Boat account and none is connected. */
export const CODE_NO_BOAT = "boat_not_connected";

/** large and xlarge need a bigger Boat plan. */
export const BoatSize = Schema.Literal("small", "default", "large", "xlarge");

export const BoatClient = [
  Schema.Struct({ type: Schema.Literal("boat.status"), id: Schema.String }),
  Schema.Struct({ type: Schema.Literal("boat.connect"), id: Schema.String, key: Schema.NonEmptyString }),
  Schema.Struct({ type: Schema.Literal("boat.disconnect"), id: Schema.String }),
  /** Answered with host.update once the machine exists; it installs and connects by itself. */
  Schema.Struct({ type: Schema.Literal("boat.create"), id: Schema.String, name: Schema.NonEmptyString, size: Schema.optional(BoatSize) }),
  Schema.Struct({ type: Schema.Literal("host.wake"), id: Schema.String, hostId: Schema.NonEmptyString }),
  Schema.Struct({ type: Schema.Literal("host.sleep"), id: Schema.String, hostId: Schema.NonEmptyString }),
] as const;

export const BoatServer = [
  /** `plan` and `balance` (dollars) are set while connected. */
  Schema.Struct({
    type: Schema.Literal("boat.account"),
    id: Schema.optional(Schema.String),
    connected: Schema.Boolean,
    plan: Schema.optional(Schema.String),
    balance: Schema.optional(Schema.Number),
  }),
] as const;
