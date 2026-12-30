use embassy_net::{Stack, dns::DnsQueryType, tcp::TcpSocket};
use embassy_time::{Duration, Timer};
use esp_println::println;
use rust_mqtt::{
    Bytes,
    buffer::AllocBuffer,
    client::{Client, options::{ConnectOptions, PublicationOptions}},
    config::{KeepAlive, SessionExpiryInterval},
    types::{MqttString, QoS, TopicName},
};

#[embassy_executor::task]
pub async fn mqtt_task(stack: Stack<'static>) {
    // Tunggu sampai jaringan mendapat IP dari DHCP
    stack.wait_config_up().await;
    println!("Jaringan siap! Memulai task MQTT...");

    let mut rx_buffer = [0; 4096];
    let mut tx_buffer = [0; 4096];
    let mut mqtt_buffer = AllocBuffer;

    loop {
        let mut socket = TcpSocket::new(stack, &mut rx_buffer, &mut tx_buffer);
        socket.set_timeout(Some(Duration::from_secs(10)));

        // Ganti dengan alamat broker Anda
        let broker_host = "broker.emqx.io";
        let dns_result = match stack.dns_query(broker_host, DnsQueryType::A).await {
            Ok(res) => res,
            Err(e) => {
                println!("Gagal DNS query: {:?}", e);
                Timer::after(Duration::from_secs(5)).await;
                continue;
            }
        };

        let broker_ip = dns_result[0];
        println!("Menghubungkan TCP ke {}:1883...", broker_ip);

        if let Err(e) = socket.connect((broker_ip, 1883)).await {
            println!("Koneksi TCP gagal: {:?}", e);
            Timer::after(Duration::from_secs(5)).await;
            continue;
        }

        let mut client = Client::<'_, _, _, 1, 1, 1>::new(&mut mqtt_buffer);
        let connect_options = ConnectOptions {
            session_expiry_interval: SessionExpiryInterval::EndOnDisconnect,
            clean_start: true,
            keep_alive: KeepAlive::Seconds(30),
            user_name: None,
            password: None,
            will: None,
        };
        if let Err(e) = client.connect(
            socket,
            &connect_options,
            Some(MqttString::try_from("esp32-embassy-device").unwrap()),
        ).await {
            println!("Gagal connect ke broker MQTT: {:?}", e);
            Timer::after(Duration::from_secs(5)).await;
            continue;
        }

        println!("Berhasil terhubung ke Broker MQTT!");

        // Kirim status online ke topic MQTT yang ditentukan.
        loop {
            let topic = unsafe {
                TopicName::new_unchecked(
                    MqttString::from_slice("/syahdan-yhhhj08767654/test").unwrap(),
                )
            };
            let res = client.publish(
                &PublicationOptions { retain: false, topic, qos: QoS::AtLeastOnce },
                Bytes::from(&br#"{"status":"online"}"#[..]),
            ).await;

            match res {
                Ok(_) => println!("Pesan terkirim!"),
                Err(e) => {
                    println!("Koneksi MQTT terputus: {:?}", e);
                    break; // Keluar dari inner loop untuk reconnect otomatis
                }
            }

            Timer::after(Duration::from_secs(5)).await;
        }
    }
}
