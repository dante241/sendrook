# API Design window: the sidebar's Mock servers and the mock bar of the open spec (switch, address,
# where the mock answers from, latency and error rate).

apidesign-mock-servers = Mock servers
apidesign-mock-port = :{ $port }
apidesign-mock-stopped = stopped
apidesign-mock-start = Start
apidesign-mock-stop = Stop
apidesign-mock-delete = Delete
apidesign-mock-server = Mock server
apidesign-mock-toggle = Mock server for { $name }
apidesign-mock-source = { $examples ->
    [0] from spec
    [one] from spec + { $examples } saved example
   *[other] from spec + { $examples } saved examples
  }
apidesign-mock-latency = Latency
apidesign-mock-ms = ms
apidesign-mock-error-rate = Error rate
apidesign-mock-percent = %
apidesign-mock-invalid-latency = Use a whole number from 0 to 60000
apidesign-mock-invalid-error-rate = Use a number from 0 to 100
