local items = redis.call('ZRANGEBYSCORE', KEYS[1], '-inf', ARGV[1], 'LIMIT', 0, ARGV[2])
local processed = 0

if #items > 0 then
    for i = 1, #items do
        -- Safely attempt to decode the JSON string
        local ok, decoded = pcall(cjson.decode, items[i])

        -- Verify decoding succeeded AND resulted in a JSON object (table)
        if ok and type(decoded) == 'table' then
            local headers = cjson.encode({
                message_type = 'delivery',
                tenant_id = decoded.tenant_id or ''
            })

            redis.call(
                'XADD', KEYS[2], '*',
                'payload', items[i],
                'headers', headers,
                'message_id', decoded.delivery_id or ''
            )
            processed = processed + 1
        else
            -- Handle malformed JSON (e.g., send to a Dead Letter Stream in KEYS[3])
            redis.call(
                'XADD', KEYS[2], '*',
                'payload', items[i],
                'error', 'invalid_json'
            )
        end
    end

    -- Remove all fetched items (both valid and invalid) so poison pills don't block the queue
    redis.call('ZREM', KEYS[1], unpack(items))
end

return processed
