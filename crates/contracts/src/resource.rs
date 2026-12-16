use crate::id::{OrganizationId, ResourceId, SpaceId, TenantId};
use core::fmt;
use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};

/// Exhaustive discriminated union describing where a resource lives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResourceScope {
    Tenant {
        tenant_id: TenantId,
    },
    Organization {
        tenant_id: TenantId,
        organization_id: OrganizationId,
    },
    Space {
        tenant_id: TenantId,
        organization_id: OrganizationId,
        space_id: SpaceId,
    },
}

impl ResourceScope {
    pub const fn tenant_id(&self) -> TenantId {
        match self {
            Self::Tenant { tenant_id }
            | Self::Organization { tenant_id, .. }
            | Self::Space { tenant_id, .. } => *tenant_id,
        }
    }

    pub const fn organization_id(&self) -> Option<OrganizationId> {
        match self {
            Self::Tenant { .. } => None,
            Self::Organization {
                organization_id, ..
            }
            | Self::Space {
                organization_id, ..
            } => Some(*organization_id),
        }
    }

    pub const fn space_id(&self) -> Option<SpaceId> {
        match self {
            Self::Tenant { .. } | Self::Organization { .. } => None,
            Self::Space { space_id, .. } => Some(*space_id),
        }
    }
}

impl<'de> Deserialize<'de> for ResourceScope {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ResourceScopeVisitor;

        impl<'de> Visitor<'de> for ResourceScopeVisitor {
            type Value = ResourceScope;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a strict ResourceScope object tagged by kind")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut kind: Option<String> = None;
                let mut tenant_id: Option<TenantId> = None;
                let mut organization_id: Option<OrganizationId> = None;
                let mut space_id: Option<SpaceId> = None;
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "kind" => {
                            if kind.is_some() {
                                return Err(de::Error::duplicate_field("kind"));
                            }
                            kind = Some(map.next_value()?);
                        }
                        "tenant_id" => {
                            if tenant_id.is_some() {
                                return Err(de::Error::duplicate_field("tenant_id"));
                            }
                            tenant_id = Some(map.next_value()?);
                        }
                        "organization_id" => {
                            if organization_id.is_some() {
                                return Err(de::Error::duplicate_field("organization_id"));
                            }
                            organization_id = Some(map.next_value()?);
                        }
                        "space_id" => {
                            if space_id.is_some() {
                                return Err(de::Error::duplicate_field("space_id"));
                            }
                            space_id = Some(map.next_value()?);
                        }
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["kind", "tenant_id", "organization_id", "space_id"],
                            ))
                        }
                    }
                }
                let kind = kind.ok_or_else(|| de::Error::missing_field("kind"))?;
                let tenant_id = tenant_id.ok_or_else(|| de::Error::missing_field("tenant_id"))?;
                match kind.as_str() {
                    "tenant" => {
                        if organization_id.is_some() {
                            return Err(de::Error::unknown_field(
                                "organization_id",
                                &["tenant_id"],
                            ));
                        }
                        if space_id.is_some() {
                            return Err(de::Error::unknown_field("space_id", &["tenant_id"]));
                        }
                        Ok(ResourceScope::Tenant { tenant_id })
                    }
                    "organization" => {
                        if space_id.is_some() {
                            return Err(de::Error::unknown_field(
                                "space_id",
                                &["tenant_id", "organization_id"],
                            ));
                        }
                        let organization_id = organization_id
                            .ok_or_else(|| de::Error::missing_field("organization_id"))?;
                        Ok(ResourceScope::Organization {
                            tenant_id,
                            organization_id,
                        })
                    }
                    "space" => {
                        let organization_id = organization_id
                            .ok_or_else(|| de::Error::missing_field("organization_id"))?;
                        let space_id =
                            space_id.ok_or_else(|| de::Error::missing_field("space_id"))?;
                        Ok(ResourceScope::Space {
                            tenant_id,
                            organization_id,
                            space_id,
                        })
                    }
                    other => Err(de::Error::unknown_variant(
                        other,
                        &["tenant", "organization", "space"],
                    )),
                }
            }
        }

        deserializer.deserialize_map(ResourceScopeVisitor)
    }
}

/// Reference to a registered resource together with its authoritative scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRef {
    pub resource_id: ResourceId,
    pub scope: ResourceScope,
}
