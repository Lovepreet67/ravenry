local index_key = KEYS[1]
local registry_key = KEYS[2]
local raw = ARGV[1]
local requested_tenant_id = ARGV[2]

local function headers_to_json(h)
    if h == nil or h == cjson.null then
        return '{}'
    end
    if type(h) == 'string' then
        -- already a JSON string, store as-is (don't encode again)
        return h
    end
    if type(h) == 'table' and next(h) == nil then
        -- cjson encodes empty tables as [] which breaks HashMap
        return '{}'
    end
    return cjson.encode(h)
end

local function safe_str(val)
    if val == nil or val == cjson.null then
        return ''
    end
    if type(val) == 'boolean' then
        return val and 'true' or 'false'
    end
    return tostring(val)
end

-- Remove previously active topics from the global registry.
local old_topics_key =
    'v1:tenant:' .. requested_tenant_id .. ':topics'

local old_topic_ids = redis.call('HVALS', old_topics_key)

for _, topic_id in ipairs(old_topic_ids) do
    redis.call(
        'SREM',
        registry_key,
        requested_tenant_id .. ':' .. topic_id
    )
end

-- Delete all keys owned by the previous projection.
local old_keys = redis.call('SMEMBERS', index_key)
for _, key in ipairs(old_keys) do
    redis.call('DEL', key)
end
redis.call('DEL', index_key)

-- An empty payload means the tenant was deleted.
if raw == '' then
    return 1
end

local projection = cjson.decode(raw)
local tenant = projection.tenant
local tenant_id = tenant.id
local dest_map = projection.topic_subscriptions

local meta_key = 'v1:tenant:' .. tenant_id .. ':meta'
local topics_key = 'v1:tenant:' .. tenant_id .. ':topics'

-- Register every new key so the next replacement can clean it up.
redis.call('SADD', index_key, meta_key)
redis.call('SADD', index_key, topics_key)

redis.call(
    'HSET', meta_key,
    'id', safe_str(tenant.id),
    'name', safe_str(tenant.name),
    'slug', safe_str(tenant.slug),
    'is_active', safe_str(tenant.is_active),
    'default_role_id', safe_str(tenant.default_role_id),
    'created_at', safe_str(tenant.created_at),
    'updated_at', safe_str(tenant.updated_at)
)

-- Register topics only when both tenant and topic are active.
if tenant.is_active and type(projection.topics) == 'table' then
    for _, topic in ipairs(projection.topics) do
        if topic.is_active then
            redis.call('HSET', topics_key, topic.path, topic.id)

            redis.call(
                'SADD',
                registry_key,
                tenant_id .. ':' .. topic.id
            )
            local topic_meta_key = 'v1:tenant:' .. tenant_id .. ':topic:' .. topic.id
            redis.call('SADD', index_key, topic_meta_key)
            redis.call(
                'HSET', topic_meta_key,
                'id', safe_str(topic.id),
                'name', safe_str(topic.name),
                'description', safe_str(topic.description),
                'path', safe_str(topic.path),
                'is_active', safe_str(topic.is_active),
                'tenant_id', safe_str(topic.tenant_id),
                'created_by', safe_str(topic.created_by),
                'last_updated_by', safe_str(topic.last_updated_by),
                'created_at', safe_str(topic.created_at),
                'updated_at', safe_str(topic.updated_at)
            )

            if type(dest_map) == 'table' and dest_map[topic.id] ~= nil then
                local dest_ids = dest_map[topic.id]
                if type(dest_ids) == 'table' and #dest_ids > 0 then
                    local subscription_key = 'v1:tenant:' .. tenant_id .. ':sub:' .. topic.id
                    redis.call('SADD', index_key, subscription_key)
                    for _, destination_id in ipairs(dest_ids) do
                        redis.call('SADD', subscription_key, safe_str(destination_id))
                    end
                end
            end
        end
    end
end

-- Project destination configuration.
if type(projection.destinations) == 'table' then
    for _, destination in ipairs(projection.destinations) do
        local dest_key =
            'v1:tenant:' .. tenant_id .. ':dest:' .. destination.id

        redis.call('SADD', index_key, dest_key)

        redis.call(
            'HSET', dest_key,
            'id', safe_str(destination.id),
            'name', safe_str(destination.name),
            'description', safe_str(destination.description),
            'kind', safe_str(destination.kind),
            'is_active', safe_str(destination.is_active),
            'tenant_id', safe_str(destination.tenant_id),
            'url', safe_str(destination.url),
            'timeout', safe_str(destination.timeout),
            'max_attempts', safe_str(destination.max_attempts),
            'retry_delay_ms', safe_str(destination.retry_delay_ms),
            'max_parallel_requests', safe_str(destination.max_parallel_requests),
            'cb_failure_threshold', safe_str(destination.cb_failure_threshold),
            'cb_open_duration_ms', safe_str(destination.cb_open_duration_ms),
            'cb_half_open_max_requests', safe_str(destination.cb_half_open_max_requests),
            'headers', headers_to_json(destination.headers),
            'created_by', safe_str(destination.created_by),
            'last_updated_by', safe_str(destination.last_updated_by),
            'created_at', safe_str(destination.created_at),
            'updated_at', safe_str(destination.updated_at)
        )
    end
end

return 1
